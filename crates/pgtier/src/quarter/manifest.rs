//! 片 manifest —— 片的唯一真源（方案 §4.4 / §4.5）。
//!
//! 两个布尔位定义读的四个时点：
//!
//! | 时点 | `part_live` | `shell_zero` | 读 |
//! |---|---|---|---|
//! | ① 搬运前 | 0 | 0 | 全量在 PG |
//! | ② 已导出已校验 | 0 | 0 | 仍读 PG（唯一双份窗口） |
//! | ③ flip 后 | 1 | 0 | 壳优先 0.2 ms + 片兜底 |
//! | ④ 清槽后 | 1 | 1 | 壳（仅 delta）→ 片行组 |
//!
//! 清空门只看 `part_live`/`shell_zero` 与片状态：**G2 = 该表全部片 `completed`**。

use crate::conf::Tuning;

/// 片状态机（`parquet_files.status`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartStatus {
    /// 已导出、已校验，但尚未确认 S3：**不是删行的门**
    Exported,
    /// S3 副本已确认（PV 落盘 + S3 已收 + 回读抽样一致）
    Completed,
    /// 合并 `rename` 连续失败，等 `audit` 重跑
    MergeFailed,
    /// 片在 PV 可读（合并与点读都用它）
    Present,
}

impl PartStatus {
    pub fn is_completed(&self) -> bool {
        matches!(self, PartStatus::Completed)
    }
}

/// PV 侧状态（与 `status` 正交）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PvState {
    /// 片在 PV，可直接读
    OnPv,
    /// 已按 LRU 淘汰，读需 restage（≤12 s，超时 20 s → `53100`）
    Evicted,
    /// 从未落到 PV（仅在 S3，灾备场景）
    Absent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartMeta {
    /// 增量序号：全量片 `seq_1`，增量片 `seq_2..`
    pub seq: u8,
    pub bytes: u64,
    pub status: PartStatus,
    pub pv_state: PvState,
    /// `id` 包络 `[id_lo, id_hi)`：片不跨季、不跨表，切点只落 `id` 边界
    pub id_lo: i64,
    pub id_hi: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub table: String,
    pub quarter: crate::quarter::Quarter,
    /// 片已上线（读可以走片）
    pub part_live: bool,
    /// 槽已清空（壳只剩 delta）
    pub shell_zero: bool,
    /// 片上线那刻的 `txid_current()`，清槽补导据此判「水位之后的新写入」
    pub part_live_xid: Option<u32>,
    pub parts: Vec<PartMeta>,
}

impl Manifest {
    pub fn new(table: impl Into<String>, quarter: crate::quarter::Quarter) -> Self {
        Self {
            table: table.into(),
            quarter,
            part_live: false,
            shell_zero: false,
            part_live_xid: None,
            parts: Vec::new(),
        }
    }

    /// **G2 硬门**：该表（该季）全部片 `completed`。
    pub fn g2_all_completed(&self) -> bool {
        !self.parts.is_empty() && self.parts.iter().all(|p| p.status.is_completed())
    }

    /// 还在等 S3 确认的片数（`exported` 状态，24 h 内必须补齐，超时报 P1）。
    pub fn pending_upload(&self) -> usize {
        self.parts
            .iter()
            .filter(|p| matches!(p.status, PartStatus::Exported))
            .count()
    }

    pub fn parts_bytes(&self) -> u64 {
        self.parts.iter().map(|p| p.bytes).sum()
    }

    /// 片总数是否已顶到 `SINK_SEQ_MAX`（顶到即 defer 到下一轮，不重拍）。
    pub fn seq_exhausted(&self, tuning: &Tuning) -> bool {
        self.parts.len() >= tuning.sink_seq_max as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quarter::Quarter;

    fn part(seq: u8, status: PartStatus) -> PartMeta {
        PartMeta {
            seq,
            bytes: 1024,
            status,
            pv_state: PvState::OnPv,
            id_lo: 0,
            id_hi: 1,
        }
    }

    #[test]
    fn g2_requires_every_part_completed() {
        let mut m = Manifest::new("t_main", Quarter::parse("26q3").unwrap());
        assert!(!m.g2_all_completed(), "空 manifest 不是 G2");
        m.parts.push(part(1, PartStatus::Exported));
        assert!(!m.g2_all_completed());
        assert_eq!(m.pending_upload(), 1);
        m.parts[0].status = PartStatus::Completed;
        assert!(m.g2_all_completed());
    }
}
