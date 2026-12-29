//! `pgtier-guard` —— 纯 SQL 分析内核。
//!
//! 边界（与方案 §1.1 / §3.4 一致）：
//! - 只做分析与分级，**不持有连接、不拼客户端文本、不改写**；改写发生在 AST 层，
//!   由 `pgtier` 调用本 crate 取「语句形状 + 表 + 注入分级」后再决定。
//! - 只依赖 `sqlparser` 与 `blake3`，可被 宿主项目注入检查的规则内核直接替换实现。
//!
//! 三层产物：
//! 1. [`analyze()`]：语句形状（DML/DDL/其他）、涉及的表、语句条数、指纹；
//! 2. [`check`]：注入分级（Clean / Suspicious / Blocked），带稳定 reason 码；
//! 3. [`fingerprint()`]：归一化后的 blake3 指纹，供 `pgtier_stats` 归并命中。

mod analyze;
mod error;
mod fingerprint;
mod inject;
mod token;

pub use analyze::{analyze, Analyze, StatementKind};
pub use error::GuardError;
pub use fingerprint::{fingerprint, fingerprint_hex, normalize};
pub use inject::{check, InjectLevel, InjectVerdict, Reason};

/// 本 crate 的统一入口：一次解析同时给出形状与分级。
///
/// 解析失败视为「不可判定」：按方案，DDL 与多语句一律拒；
/// 解析错误本身交调用方决定（业务侧保持 fail-open，见 `pgtier::config::Tuning::fail_open`）。
pub fn inspect(sql: &str) -> Result<(Analyze, InjectVerdict), GuardError> {
    let a = analyze(sql)?;
    let v = check(sql);
    Ok((a, v))
}
