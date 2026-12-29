//! 池级分派（方案 §3.3）。
//!
//! `ro 池 → 从库 + SET ROLE <ROLE_RO>`、`rw 池 → 主库 + SET ROLE <ROLE_RW>`；
//! `rw` 永不指向从库。**唯一的例外**是按叶状态改道：
//! ① 命中片（`part_live=1`）的读——片只在主库侧可见；
//! ② `visible_lsn` 未追上的叶——该叶最近一次写之后，从库还没回放到那个 LSN。
//!
//! 两条例外都**只影响当次请求、不设粘滞**：下一次请求按当时状态重新判。

/// 池的三类。`His` 是 `PG_DB_HIS`（备份库），旁路、不经代理。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolKind {
    Ro,
    Rw,
    His,
}

/// 该次读落哪里。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadTarget {
    Replica,
    Primary(PrimaryWhy),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryWhy {
    /// ① 命中片：`part_live=1` 的叶
    PartLive,
    /// ② `visible_lsn` 未追上
    VisibleLsnAhead,
    /// 从库全摘（lag 超限或不可达）
    NoReplica,
}

/// 判定一次读的落点。三个输入都来自「按叶」的状态缓存，不来自语句本身。
pub fn decide_read(part_live: bool, lsn_ahead: bool, replica_available: bool) -> ReadTarget {
    if part_live {
        return ReadTarget::Primary(PrimaryWhy::PartLive);
    }
    if !replica_available {
        return ReadTarget::Primary(PrimaryWhy::NoReplica);
    }
    if lsn_ahead {
        return ReadTarget::Primary(PrimaryWhy::VisibleLsnAhead);
    }
    ReadTarget::Replica
}

/// `visible_lsn` 的「未追上」判定：`replay_lsn < visible_lsn` 即该叶当次走主库。
///
/// 读不到 `pg_last_wal_replay_lsn()` 的托管实例退化为保守窗：该叶最后一次写入后
/// `VISIBLE_LSN_CONSERVATIVE_SECS`（5 s）内一律走主库。
pub fn lsn_ahead(replay_lsn: Option<u64>, visible_lsn: Option<u64>, conservative: bool) -> bool {
    match (replay_lsn, visible_lsn) {
        (Some(r), Some(v)) => r < v,
        _ => conservative,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_live_wins() {
        assert_eq!(
            decide_read(true, false, true),
            ReadTarget::Primary(PrimaryWhy::PartLive)
        );
    }

    #[test]
    fn replica_is_default() {
        assert_eq!(decide_read(false, false, true), ReadTarget::Replica);
    }

    #[test]
    fn lsn_ahead_goes_primary() {
        assert_eq!(
            decide_read(false, true, true),
            ReadTarget::Primary(PrimaryWhy::VisibleLsnAhead)
        );
    }

    #[test]
    fn lsn_unknown_falls_back_to_conservative_window() {
        assert!(lsn_ahead(None, Some(10), true));
        assert!(!lsn_ahead(None, Some(10), false));
        assert!(lsn_ahead(Some(9), Some(10), false));
        assert!(!lsn_ahead(Some(10), Some(10), false));
    }
}
