//! 读路径：点读两态 + 片行组，窗口外只放点读（方案 §3.1 / §4.5）。
//!
//! 读的形状只有三种：
//! - **点读**（`id = 常量`）：反解季 → 查该季槽两态（活行 / 未命中）→ 未命中读基线行组；
//! - **窗口内范围**：`N` 张 `live` 季表 + `FROM ONLY <源表>` 共 5 支；
//! - **窗口外**：只接受点读，其余一律 `0A000` + `DETAIL` 指向 ES。
//!
//! 不做的事（已否决）：整季装壳回写、读时行级回填、统一读路径装表。

use crate::quarter::Quarter;

/// 读的形状。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadShape {
    /// `id = 常量`，且能反解出季
    Point { table: String, quarter: Quarter },
    /// 窗口内范围（无季信息或反解季落在环内 `live` 集合）
    RangeInWindow {
        table: String,
        live_quarters: Vec<Quarter>,
    },
    /// 窗口外非点读：`0A000`
    Rejected { table: String, detail: String },
}

/// 点读时该季槽的两种状态（决定要不要读基线片）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellLookup {
    /// 壳有活行（`ON CONFLICT` 后的最新版本）：直接返回，**不读片**
    HitShell,
    /// 壳未命中：读基线（源表行组 / 片行组）
    MissShell,
}

/// 片读的路由结果：manifest 二分定位唯一片 → row group 统计定位唯一一组。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartRoute {
    pub part_seq: u8,
    pub row_group: Option<u32>,
    /// 片不在 PV：需要 restage（≤12 s；超时 20 s 报 `53100`）
    pub needs_restage: bool,
}

/// 点读延迟口径（方案 §3.1 表）——用于验收断言与告警阈值，不参与路由。
#[derive(Debug, Clone, Copy)]
pub struct LatencyBudget {
    pub shell_hit_ms: f64,
    pub hot_part_p99_ms: f64,
    pub cold_part_p99_ms: f64,
    pub restage_secs: f64,
}

impl Default for LatencyBudget {
    fn default() -> Self {
        Self {
            shell_hit_ms: 0.2,
            hot_part_p99_ms: 30.0,
            cold_part_p99_ms: 250.0,
            restage_secs: 12.0,
        }
    }
}
