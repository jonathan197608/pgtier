//! PV（独立盘）预算：片区配额、淘汰、restage、背压（方案 §4.4 / §4.6）。
//!
//! 数字（`667 GB` 独立盘，不进 PG 的 3.64 T 账）：
//! 片区 500 GB + `.tmp` 90 GB + restage 4 GB + 硬门 160 GB = 664 ≤ 667（余 3 GB 给文件系统）。
//!
//! 两个阀门，不靠假设：
//! - **淘汰**：片区到 0.90（450 GB）触发 LRU，淘汰到 0.80（400 GB）停；
//! - **背压**：导出前核「片区余量 ≥ 90 GB + 硬门 160 GB」，不足则先淘汰，仍不足即 `53100`。

use crate::conf::Tuning;

/// 导出前的准入结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    Ok,
    /// 先淘汰已备份的片（只删 `completed`；淘汰窗 09:00–21:00，夜间不足只做最小必要）
    NeedsEvict,
    /// 硬门不足：`53100` 背压
    Backpressure {
        need: u64,
        free: u64,
    },
}

/// PV 账本。`used` 为当前片区驻留字节（`exported`/`completed`/`restored` 之和）。
#[derive(Debug, Clone)]
pub struct Budget {
    pub part_quota: u64,
    pub hard_gate: u64,
    pub export_peak: u64,
    pub evict_trigger_pct: f64,
    pub evict_stop_pct: f64,
}

impl Budget {
    pub fn from_tuning(t: &Tuning) -> Self {
        Self {
            part_quota: t.pv_part_budget_bytes,
            hard_gate: t.pv_hard_gate_bytes,
            export_peak: t.sink_export_pv_bytes,
            evict_trigger_pct: t.pv_evict_trigger_pct,
            evict_stop_pct: t.pv_evict_stop_pct,
        }
    }

    pub fn trigger_bytes(&self) -> u64 {
        (self.part_quota as f64 * self.evict_trigger_pct) as u64
    }

    pub fn stop_bytes(&self) -> u64 {
        (self.part_quota as f64 * self.evict_stop_pct) as u64
    }

    /// 是否该触发淘汰。
    pub fn should_evict(&self, used: u64) -> bool {
        used >= self.trigger_bytes()
    }

    /// 导出准入：`free` 为盘上剩余字节。
    pub fn admit(&self, used: u64, free: u64) -> Admission {
        let need = self.export_peak + self.hard_gate;
        if free >= need + (self.part_quota.saturating_sub(used)) {
            return Admission::Ok;
        }
        if free < need {
            return Admission::Backpressure { need, free };
        }
        Admission::NeedsEvict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conf::GIB;

    #[test]
    fn thresholds_match_plan() {
        let b = Budget::from_tuning(&Tuning::default());
        assert_eq!(b.part_quota, 500 * GIB);
        assert_eq!(b.trigger_bytes(), 450 * GIB);
        assert_eq!(b.stop_bytes(), 400 * GIB);
    }

    #[test]
    fn backpressure_when_hard_gate_missing() {
        let b = Budget::from_tuning(&Tuning::default());
        assert!(matches!(
            b.admit(0, 100 * GIB),
            Admission::Backpressure { .. }
        ));
    }
}
