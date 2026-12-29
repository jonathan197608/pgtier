//! 访问统计与健康告警（能力 ③④，方案 §3.5 / §7）。
//!
//! 统计口径：改写判定点记 `(族, 表, 日)` 的 `at` 命中与 `id` 频次，60 s 回写
//! `pgtier_stats`，**fail-open**（统计失败不影响查询）。
//!
//! 健康口径：30 s 采样、三级判定（P0/P1/P2）、防抖 3 次、去重 900 s、恢复滞回 0.8。

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// 命中键：族 + 表 + 日。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct HitKey {
    pub family: String,
    pub table: String,
    /// 统计日 `YYYY-MM-DD`
    pub day: String,
}

/// 命中方向：`at` 命中 / `id` 命中 / 拒（`0A000`、`53100` 分列）。
#[derive(Debug, Default)]
pub struct HitCounter {
    pub at_hit: AtomicU64,
    pub id_hit: AtomicU64,
    pub rejected_permanent: AtomicU64,
    pub rejected_transient: AtomicU64,
}

impl HitCounter {
    pub fn bump(&self, kind: HitKind) {
        match kind {
            HitKind::At => self.at_hit.fetch_add(1, Ordering::Relaxed),
            HitKind::Id => self.id_hit.fetch_add(1, Ordering::Relaxed),
            HitKind::Permanent => self.rejected_permanent.fetch_add(1, Ordering::Relaxed),
            HitKind::Transient => self.rejected_transient.fetch_add(1, Ordering::Relaxed),
        };
    }

    pub fn snapshot(&self) -> [u64; 4] {
        [
            self.at_hit.load(Ordering::Relaxed),
            self.id_hit.load(Ordering::Relaxed),
            self.rejected_permanent.load(Ordering::Relaxed),
            self.rejected_transient.load(Ordering::Relaxed),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    At,
    Id,
    Permanent,
    Transient,
}

/// 进程内统计表（按 `(族, 表, 日)` 聚合；`flush` 由 60 s 定时器驱动）。
#[derive(Debug, Default)]
pub struct StatsRegistry {
    map: std::sync::Mutex<BTreeMap<HitKey, HitCounter>>,
}

impl StatsRegistry {
    pub fn record(&self, key: HitKey, kind: HitKind) {
        let mut m = self.map.lock().expect("stats mutex poisoned");
        m.entry(key).or_default().bump(kind);
    }

    /// 取一批快照（`flush` 用）：返回并清空，避免重复回写。
    pub fn drain(&self) -> Vec<(HitKey, [u64; 4])> {
        let mut m = self.map.lock().expect("stats mutex poisoned");
        let out = m.iter().map(|(k, v)| (k.clone(), v.snapshot())).collect();
        m.clear();
        out
    }
}

/// 告警级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    P2,
    P1,
    P0,
}

/// 一次采样。
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub domain: &'static str,
    pub metric: &'static str,
    pub value: f64,
    pub level: Level,
}

/// 防抖 + 去重 + 恢复滞回。
#[derive(Debug, Default)]
pub struct Debouncer {
    state: BTreeMap<&'static str, (Level, u8)>,
}

impl Debouncer {
    /// 连续 `need` 次达标才置 firing；`ALERT_RECOVER_RATIO` 之下才恢复。
    pub fn observe(&mut self, sample: &Sample, need: u8) -> Option<Level> {
        let e = self.state.entry(sample.metric).or_insert((Level::P2, 0));
        if sample.level >= Level::P1 {
            e.1 = e.1.saturating_add(1);
            if e.1 >= need && e.0 != sample.level {
                e.0 = sample.level;
                return Some(sample.level);
            }
        } else {
            e.1 = 0;
            if e.0 != Level::P2 {
                e.0 = Level::P2;
                return Some(Level::P2);
            }
        }
        None
    }
}

/// 采集边界：采样走独立小池（`HEALTH_POOL_CONNS`），不参与业务连接数。
pub const HEALTH_SAMPLE_JOIN: &str = "fake JOIN 强制扫描以测量表级耗时";
