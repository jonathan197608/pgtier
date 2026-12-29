//! 错误码只有两族（方案 §8.2）。
//!
//! - **永久类**：`0A000` + `HINT 'permanent'`，客户端不重试（六类触发，见 [`ErrorKind`]）；
//! - **瞬态类**：`53100`，退避重试必收敛（五类触发）。
//!
//! 两族都**不返空集**、都带 `DETAIL`。这不是普通的结构化错误，而是协议层要原样
//! 透给客户端的 `ErrorResponse` 字段，所以 [`PgError`] 自带 `sqlstate/hint/detail`。

use std::fmt;

use crate::quarter::Quarter;

/// 两族共 11 类触发。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    // ---- 永久类（0A000）----
    /// 缺 `id`（受管 2 族的写与点读恒带 `id`，取号不接入）
    MissingId,
    /// class 未登记（写目标无法确定）
    ClassUnknown { table: String },
    /// 该季绑定的槽缺失（未过建池门线）或槽已被回收
    SlotMissing { table: String, quarter: Quarter },
    /// `id` 反解不出季（编码异常 / 越过 `quarter_bounds` 包络）
    QuarterUnresolvable { id: i64 },
    /// 已开始导出季的 `DELETE`（`exporting` 起一律拒，片侧因此没有墓碑）
    DeleteOnExporting { table: String, quarter: Quarter },
    /// 窗口外非点读（`id IN`、区间、`at` 断言）：带 `DETAIL` 指向 ES
    RangeOutsideWindow { table: String, detail: String },

    // ---- 瞬态类（53100）----
    /// `backfilling`（≤2.4 min）：该季行被劈成源表/季表两半，读写都拒
    Backfilling { table: String, quarter: Quarter },
    /// 壳 delta > `SHELL_DELTA_MAX_BYTES`（2 GiB）且未合并
    DeltaOverLimit {
        table: String,
        quarter: Quarter,
        bytes: u64,
    },
    /// 片不在 PV，restage 超时（20 s）
    RestageTimeout { part: String },
    /// PV 硬门背压（片区 + 硬门余量不足，等待淘汰）
    PvBackpressure { need: u64, free: u64 },
    /// 片锁等待超时（5 s）
    PartLockTimeout { part: String },
}

impl ErrorKind {
    pub fn is_permanent(&self) -> bool {
        matches!(
            self,
            ErrorKind::MissingId
                | ErrorKind::ClassUnknown { .. }
                | ErrorKind::SlotMissing { .. }
                | ErrorKind::QuarterUnresolvable { .. }
                | ErrorKind::DeleteOnExporting { .. }
                | ErrorKind::RangeOutsideWindow { .. }
        )
    }
}

/// 协议层可序列化的错误：`sqlstate` + 可选 `HINT` + `DETAIL`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PgError {
    pub kind: ErrorKind,
}

impl PgError {
    pub fn new(kind: ErrorKind) -> Self {
        Self { kind }
    }

    /// SQLSTATE：只有 `0A000` 与 `53100` 两个值。
    pub fn sqlstate(&self) -> &'static str {
        if self.kind.is_permanent() {
            "0A000"
        } else {
            "53100"
        }
    }

    /// `HINT`：永久类固定 `permanent`，瞬态类给重试提示。
    pub fn hint(&self) -> Option<&'static str> {
        if self.kind.is_permanent() {
            Some("permanent")
        } else {
            Some("transient, retry with backoff")
        }
    }

    /// `DETAIL`：人能读的一句话，两族都必须有。
    pub fn detail(&self) -> String {
        match &self.kind {
            ErrorKind::MissingId => "受管族的语句必须带 id 谓词".into(),
            ErrorKind::ClassUnknown { table } => format!("表 {table} 未在 classes 登记"),
            ErrorKind::SlotMissing { table, quarter } => {
                format!("{table} 的 {quarter} 没有绑定槽")
            }
            ErrorKind::QuarterUnresolvable { id } => format!("id={id} 反解不出季"),
            ErrorKind::DeleteOnExporting { table, quarter } => {
                format!("{table} 的 {quarter} 已开始导出，DELETE 不再受理")
            }
            ErrorKind::RangeOutsideWindow { table, detail } => {
                format!("{table} 的范围查询落在在库窗口外：{detail}，请走 ES")
            }
            ErrorKind::Backfilling { table, quarter } => {
                format!("{table} 的 {quarter} 正在搬入季表（backfilling），请退避重试")
            }
            ErrorKind::DeltaOverLimit {
                table,
                quarter,
                bytes,
            } => {
                format!("{table} 的 {quarter} 壳增量 {bytes} 字节超过合并门限")
            }
            ErrorKind::RestageTimeout { part } => format!("片 {part} 从 S3 拉回超时"),
            ErrorKind::PvBackpressure { need, free } => {
                format!("PV 余量不足：need={need} free={free}")
            }
            ErrorKind::PartLockTimeout { part } => format!("片 {part} 的锁等待超时"),
        }
    }
}

impl fmt::Display for PgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (SQLSTATE {})", self.detail(), self.sqlstate())
    }
}

impl std::error::Error for PgError {}

/// 进程内错误（装配、IO、协议、未实现的骨架桩）。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("config: {0}")]
    Config(String),

    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("protocol: {0}")]
    Protocol(String),

    #[error(transparent)]
    Pg(#[from] PgError),

    #[error("guard: {0}")]
    Guard(String),

    #[error("todo: {0}")]
    Todo(String),

    #[error("unsupported: {0}")]
    Unsupported(String),
}
