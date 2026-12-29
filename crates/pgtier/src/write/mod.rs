//! 写路径：**写只落壳** + 行级促升（方案 §3.2 / §4.5）。
//!
//! 三条不变量：
//! - 写恒落壳：新 `id` 直插壳；存量行「壳未命中即同事务促升」——**不按 `state` 决定落点**，
//!   `state` 只决定基线在源表/槽/片；
//! - 一行只促升一次：源表靠 `DELETE … RETURNING` 天然原子；片靠
//!   `INSERT … ON CONFLICT DO NOTHING` + 唯一索引（片侧无墓碑）；
//! - 促升只搬原行，业务的 `SET` 另发 `UPDATE`（不并入冲突分支，否则并发少加一次）。

use crate::quarter::{Quarter, SlotName};

/// 写落点判定。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteTarget {
    /// 新 `id` 直插：`<源表>_qs<k>`（当季槽）
    SlotIfEmpty(SlotName),
    /// 存量行：先查壳，未命中即促升
    PromoteThenUpdate { slot: SlotName, quarter: Quarter },
    /// 槽已归还的季：写落迟到写壳
    LateWrite(SlotName),
    /// 未 `live` 的叶（刚升 A、8 张表与索引在建）：写就地落源表
    SourceTable(String),
}

/// 促升的基线来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Baseline {
    /// 源表：到期季尚未搬入槽，或 B 类尚未升 A 的历史季（1–3 ms）
    SourceTable,
    /// 片：已 `sunk`（热 5–10 ms / 冷 ≈0.1 s；不在 PV 先 restage）
    Part,
}

/// 促升结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromoteOutcome {
    /// 是否真的搬了一行（`false` = 壳已命中，只需改壳）
    pub promoted: bool,
    pub baseline: Option<Baseline>,
    /// 取不到行（两处都没有）：业务侧按 `rowCount=0` 处理
    pub missing: bool,
}

/// 促升「谁先谁后」的固定顺序：先壳，再基线，拿到 0 行后**再查一次壳**
/// （READ COMMITTED 下新语句取新快照即见已提交的促升行；RR/Serializable 遇并发
/// 直接 `40001` 整事务重试，重试时壳已命中）。
pub const PROMOTE_ORDER: &[&str] = &["shell", "baseline", "shell-again"];

/// 业务 `INSERT … ON CONFLICT DO NOTHING` 在 `sunk` 季一律 `0A000`：
/// 壳里没有该 `id` 会被当成无冲突而插重。网关自己拼的促升语句不受此限（内部白名单）。
pub fn business_upsert_allowed(quarter_sunk: bool) -> bool {
    !quarter_sunk
}
