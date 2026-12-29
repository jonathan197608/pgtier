//! 内置面调优常量（方案附录 A.1）。
//!
//! 约束：**随 crate 发布、业务无关、集成方一行不配**。这里不允许出现表名、
//! 服务名、地址、账号；业务面（schema、族与 class 清单、窗口）走 [`crate::config::Config`]。

/// GiB / MiB 的字节数常量，避免每处手写位移。
pub const GIB: u64 = 1024 * 1024 * 1024;
pub const MIB: u64 = 1024 * 1024;

/// 全部调优与护栏。字段与方案附录 A.1 一一对应，改值必须同步方案。
#[derive(Debug, Clone)]
pub struct Tuning {
    // ---- 窗口与分类 ----
    /// 在库窗口 N（含当季）：季龄 ≥ N 即 `sunk`；只能下调不能上调
    pub in_library_quarters: u8,
    /// A/B 唯一判据：≥ 此值进 A 类
    pub leaf_max_bytes: u64,
    /// 连续 N 天越线才置切，防单日尖峰抖动
    pub leaf_promote_streak: u8,
    /// 未来两季「可绑」下限（环内空槽 + 延迟位够用）
    pub precreate_ahead_quarters: u8,
    /// 环内空槽下限（空槽不变量）
    pub empty_slot_min: u8,
    /// 槽池大小：7 槽 = 4 在库 + 2 延迟位 + 1 空
    pub slot_pool_size: u8,

    // ---- 语句护栏 ----
    pub max_rows: u64,
    pub statement_timeout_secs: u32,
    pub max_stmt_bytes: usize,
    pub max_leaf_txn_bytes: u64,

    // ---- 主从 ----
    pub replica_max_lag_secs: u64,
    pub visible_lsn_ttl_secs: u64,
    pub visible_lsn_conservative_secs: u64,

    // ---- 统计与健康 ----
    pub stats_interval_secs: u64,
    pub stats_retention_days: u32,
    pub health_interval_secs: u64,
    pub health_debounce: u8,
    pub health_pool_conns: u8,
    pub alert_dedup_secs: u64,
    pub alert_recover_ratio: f64,
    pub lock_wait_warn_secs: u64,
    pub long_xact_warn_secs: u64,

    // ---- 片与壳 ----
    /// 切片上限；点读按 row group 定位
    pub tier_part_max_bytes: u64,
    /// 壳 delta 唯一合并门限（全库一条）
    pub shell_delta_max_bytes: u64,
    /// 清槽前允许的壳 delta 上限
    pub shell_trunc_delta_max: u64,
    pub sink_seq_max: u8,
    pub merge_retry_max: u8,

    // ---- 下沉/季化 ----
    pub backfill_batch_rows: u64,
    pub backfill_inflight_max: u8,
    pub backfill_day_max_bytes: u64,
    pub backfill_night_quota: u8,
    pub backfill_overhead_bytes: u64,
    pub cold_natural_window_days: u8,
    pub cold_move_max_secs: u64,
    pub sink_defer_rounds_max: u8,
    pub sink_stall_recheck_secs: u64,
    pub sink_round_min_gap_secs: u64,
    pub sink_lock_max_minutes: u64,
    pub sink_snap_lock_timeout_secs: u64,
    pub sink_resnap_backoff_secs: u64,
    pub sink_upload_readback_sample: u32,
    pub sink_export_pv_bytes: u64,
    pub sink_inflight_per_table: u8,

    // ---- PV ----
    pub pv_capacity_bytes: u64,
    pub pv_part_budget_bytes: u64,
    pub pv_evict_trigger_pct: f64,
    pub pv_evict_stop_pct: f64,
    pub pv_tmp_bytes: u64,
    pub pv_restage_bytes: u64,
    pub pv_hard_gate_bytes: u64,
    pub restage_timeout_secs: u64,
    pub restage_max_inflight: u8,
    pub pv_upload_lag_hours: u64,

    // ---- S3 ----
    pub s3_keep_years: u8,
    pub s3_upload_max_bytes_per_sec: u64,
    pub s3_readback_sample: u32,

    // ---- 窗口与开关 ----
    /// 季化/下沉/压实窗口（晚间）
    pub backfill_window: (&'static str, &'static str),
    /// PV 淘汰窗口（白天）
    pub pv_evict_window: (&'static str, &'static str),
    /// 命中片时是否允许回退主库（方案：是，不设粘滞）
    pub fail_open: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            in_library_quarters: 4,
            leaf_max_bytes: 4 * GIB,
            leaf_promote_streak: 3,
            precreate_ahead_quarters: 2,
            empty_slot_min: 1,
            slot_pool_size: 7,

            max_rows: 1_000_000,
            statement_timeout_secs: 60,
            max_stmt_bytes: MIB as usize,
            max_leaf_txn_bytes: 2 * GIB,

            replica_max_lag_secs: 10,
            visible_lsn_ttl_secs: 60,
            visible_lsn_conservative_secs: 5,

            stats_interval_secs: 60,
            stats_retention_days: 400,
            health_interval_secs: 30,
            health_debounce: 3,
            health_pool_conns: 2,
            alert_dedup_secs: 900,
            alert_recover_ratio: 0.8,
            lock_wait_warn_secs: 30,
            long_xact_warn_secs: 600,

            tier_part_max_bytes: 256 * MIB,
            shell_delta_max_bytes: 2 * GIB,
            shell_trunc_delta_max: 64 * MIB,
            sink_seq_max: 8,
            merge_retry_max: 3,

            backfill_batch_rows: 200_000,
            backfill_inflight_max: 6,
            backfill_day_max_bytes: 20 * GIB,
            backfill_night_quota: 12,
            backfill_overhead_bytes: 24 * GIB,
            cold_natural_window_days: 7,
            cold_move_max_secs: 600,
            sink_defer_rounds_max: 3,
            sink_stall_recheck_secs: 3600,
            sink_round_min_gap_secs: 600,
            sink_lock_max_minutes: 5,
            sink_snap_lock_timeout_secs: 2,
            sink_resnap_backoff_secs: 30,
            sink_upload_readback_sample: 3,
            sink_export_pv_bytes: 90 * GIB,
            sink_inflight_per_table: 1,

            pv_capacity_bytes: 667 * GIB,
            pv_part_budget_bytes: 500 * GIB,
            pv_evict_trigger_pct: 0.90,
            pv_evict_stop_pct: 0.80,
            pv_tmp_bytes: 90 * GIB,
            pv_restage_bytes: 4 * GIB,
            pv_hard_gate_bytes: 160 * GIB,
            restage_timeout_secs: 20,
            restage_max_inflight: 8,
            pv_upload_lag_hours: 24,

            s3_keep_years: 10,
            s3_upload_max_bytes_per_sec: 3_800_000,
            s3_readback_sample: 3,

            backfill_window: ("22:00", "08:00"),
            pv_evict_window: ("09:00", "21:00"),
            fail_open: true,
        }
    }
}

/// 调度时刻（cron 表达式，方案 §附录 A.1）。
pub mod cron {
    /// 每日 03:00：`plan`（B 类体量、空槽、队列）
    pub const PLAN: &str = "0 3 * * *";
    /// 每日 03:30：`precreate`（未来两季可绑核对）
    pub const PRECREATE: &str = "30 3 * * *";
    /// 每日 22:30：季龄扫描（进下沉队列）
    pub const QUARTER_SINK: &str = "30 22 * * *";
    /// 每日 04:00：`audit`
    pub const AUDIT: &str = "0 4 * * *";
    /// 季首 00:05：翻当季壳 `live`
    pub const QUARTER_LIVE: &str = "5 0 1 1,4,7,10 *";
    /// 每日 05:00：量 B 类体量判升 A
    pub const LEAF_PROMOTE: &str = "0 5 * * *";
}

/// 环境变量名（部署面，方案 §5.4）。
pub mod env {
    pub const PGTIER_CONF: &str = "PGTIER_CONF";
    pub const PG_HOST: &str = "PG_HOST";
    pub const PG_PORT: &str = "PG_PORT";
    pub const PG_PORT_RO: &str = "PG_PORT_RO";
    pub const PG_DB: &str = "PG_DB";
    pub const PG_DB_HIS: &str = "PG_DB_HIS";
    pub const PG_USER: &str = "PG_USER";
    pub const PG_USER_OTHER: &str = "PG_USER_OTHER";
    pub const PG_APP: &str = "PG_APP";
    pub const PG_GATEWAY: &str = "PG_GATEWAY";
    pub const PG_QUARTER_SPLIT: &str = "PG_QUARTER_SPLIT";
    pub const SQLI_CHECK: &str = "SQLI_CHECK";
}
