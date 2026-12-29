//! 元数据（方案 §5.1 / §5.3）：`pgtier_meta` 与 `pgtier_stats`。
//!
//! 两条口径：
//! - `slot_map`（季 ↔ 槽绑定）**在库里**——一行一季、改绑一条 `UPDATE`（单事务原子），
//!   业务实例按 `ver` 30 s TTL 懒刷新；PV/S3 上的 `slot_map.json` 只是导出快照；
//! - 统计表一次性建、运行期只 upsert；`duck` 只读聚合，不写业务表。

use serde::{Deserialize, Serialize};

/// 连接池别名（worker 与端点共用；`duck` 用登录账号本身、不 `SET ROLE`）。
pub type Pool = sqlx::PgPool;

pub mod tables {
    /// 元数据 schema（业务面配置的 `schema` 之外，元数据固定落这里）
    pub const META_SCHEMA: &str = "pgtier_meta";
    /// 统计 schema
    pub const STATS_SCHEMA: &str = "pgtier_stats";

    pub const QUARTERS: &str = "pgtier_meta.quarters";
    pub const LEAF_SPLIT: &str = "pgtier_meta.leaf_split";
    pub const CLASSES: &str = "pgtier_meta.classes";
    pub const LEAF_SIZE: &str = "pgtier_meta.leaf_size";
    pub const QUARTER_BOUNDS: &str = "pgtier_meta.quarter_bounds";
    pub const ALERT_SILENCE: &str = "pgtier_meta.alert_silence";
    pub const SLOT_MAP: &str = "pgtier_meta.slot_map";
    /// ⑥ 起新增：片 manifest 的索引（manifest 本体在 PV/S3，库里只存索引与状态）
    pub const PARQUET_FILES: &str = "pgtier_meta.parquet_files";
}

/// 季 ↔ 槽绑定的一行。`ver` 单调递增，实例按 TTL 懒刷新。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotMapEntry {
    pub quarter: String,
    pub slot: String,
    pub state: SlotState,
    pub ver: i64,
}

/// 槽状态（只决定「基线在哪」，不决定写入落点）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotState {
    /// 已绑定、未上线：基线仍在源表
    Pending,
    /// 搬移中（≤2.4 min）：该叶读写都拒 `53100`
    Backfilling,
    /// 搬移完成、索引在位
    Moved,
    /// 已上线：读写都走槽
    Live,
    /// 已下沉：基线在片
    Sunk,
    /// 已归还空槽
    Returned,
}

impl SlotState {
    pub fn as_str(&self) -> &'static str {
        match self {
            SlotState::Pending => "pending",
            SlotState::Backfilling => "backfilling",
            SlotState::Moved => "moved",
            SlotState::Live => "live",
            SlotState::Sunk => "sunk",
            SlotState::Returned => "returned",
        }
    }

    /// 该季是否允许业务 `INSERT … ON CONFLICT DO NOTHING`（`sunk` 季一律 `0A000`）。
    pub fn accepts_business_upsert(&self) -> bool {
        !matches!(self, SlotState::Sunk)
    }
}

/// A/B 台账的一行（`classes`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassEntry {
    pub table: String,
    pub class: char,
    pub promoted_at: Option<chrono::DateTime<chrono::Utc>>,
}
