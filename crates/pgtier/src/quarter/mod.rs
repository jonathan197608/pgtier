//! 季的表示、`id` 反解、槽池命名与片 manifest。
//!
//! 三条口径（方案 §2、§4.5）：
//! - **季不进表名**：季只决定「绑哪个槽」，槽名 `<源表>_qs<k>` / `<源表>_qlate`；
//! - **`id` 是唯一的时间编码**：`id = (秒 − 基数) << 32 | 序列`，季区间 `[lo, hi)` 落库表；
//! - **manifest 是片的唯一真源**：`part_live` / `shell_zero` 两个布尔位决定读的四个时点。

pub mod bounds;
pub mod id;
pub mod manifest;
pub mod slot;

pub use bounds::{Bound, QuarterBounds};
pub use manifest::{Manifest, PartMeta, PartStatus, PvState};
pub use slot::{Slot, SlotName};

use std::fmt;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// 自然季：`year` 四位年份、`q` 1..=4。显示为 `26q3`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Quarter {
    pub year: i32,
    pub q: u8,
}

impl Quarter {
    pub fn new(year: i32, q: u8) -> Option<Self> {
        if (1..=4).contains(&q) && (2000..=2999).contains(&year) {
            Some(Self { year, q })
        } else {
            None
        }
    }

    /// 解析 `26q3` / `2026q3` 两种写法。
    pub fn parse(s: &str) -> Option<Self> {
        let (y, q) = s.split_once(['q', 'Q'])?;
        let y: i32 = y.trim().parse().ok()?;
        let q: u8 = q.trim().parse().ok()?;
        let year = if y < 100 { 2000 + y } else { y };
        Self::new(year, q)
    }

    /// 绝对季序（用于 `age`、`next`、`prev`）：`year * 4 + (q - 1)`。
    pub fn index(&self) -> i64 {
        self.year as i64 * 4 + (self.q as i64 - 1)
    }

    pub fn from_index(i: i64) -> Option<Self> {
        let year = i.div_euclid(4) as i32;
        let q = (i.rem_euclid(4) + 1) as u8;
        Self::new(year, q)
    }

    pub fn next(&self) -> Self {
        Self::from_index(self.index() + 1).expect("index 合法")
    }

    pub fn prev(&self) -> Self {
        Self::from_index(self.index() - 1).expect("index 合法")
    }

    /// 季的起点（含）：季度首日 00:00:00 UTC 的秒级时间戳。
    pub fn start_secs(&self) -> i64 {
        let month = 3 * (self.q as u32 - 1) + 1;
        NaiveDate::from_ymd_opt(self.year, month, 1)
            .expect("季度首日合法")
            .and_hms_opt(0, 0, 0)
            .expect("零点合法")
            .and_utc()
            .timestamp()
    }

    /// 季的终点（不含）：下一季起点的秒级时间戳。
    pub fn end_secs(&self) -> i64 {
        self.next().start_secs()
    }

    /// 该季的 `id` 包络 `[lo, hi)`：`(季起点 − 基数) << 32`。
    pub fn bounds(&self, base_epoch_secs: i64) -> (i64, i64) {
        let lo = (self.start_secs() - base_epoch_secs) << 32;
        let hi = (self.end_secs() - base_epoch_secs) << 32;
        (lo, hi)
    }

    /// 季龄：相对 `current` 已经过去几季（同季为 0，历史季为正）。
    pub fn age(&self, current: &Quarter) -> i32 {
        (current.index() - self.index()) as i32
    }

    pub fn label(&self) -> String {
        format!("{:02}q{}", self.year % 100, self.q)
    }
}

impl fmt::Display for Quarter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// 连续 `n` 季的窗口，包含 `current`（在库窗口 = [`Self::window`(current, N)]）。
pub fn window(current: Quarter, n: u8) -> Vec<Quarter> {
    let n = n.max(1) as i64;
    (0..n)
        .map(|k| Quarter::from_index(current.index() - k).expect("index 合法"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_display() {
        assert_eq!(Quarter::parse("26q3").unwrap().label(), "26q3");
        assert_eq!(Quarter::parse("2026Q4").unwrap().label(), "26q4");
        assert!(Quarter::parse("26q5").is_none());
    }

    #[test]
    fn start_and_end() {
        let q = Quarter::parse("26q3").unwrap();
        // 2026-07-01 00:00:00 UTC
        assert_eq!(q.start_secs(), 1_782_864_000);
        assert_eq!(q.end_secs(), Quarter::parse("26q4").unwrap().start_secs());
    }

    #[test]
    fn bounds_are_shifted_by_base() {
        let q = Quarter::parse("26q3").unwrap();
        let base = id::BASE_EPOCH_SECS;
        let (lo, hi) = q.bounds(base);
        assert_eq!(lo, (q.start_secs() - base) << 32);
        assert!(lo < hi);
    }

    #[test]
    fn window_starts_at_current() {
        let cur = Quarter::parse("27q2").unwrap();
        let w = window(cur, 4);
        assert_eq!(
            w.iter().map(|q| q.label()).collect::<Vec<_>>(),
            vec!["27q2", "27q1", "26q4", "26q3"]
        );
    }
}
