//! 季 → `[lo, hi)` 包络表。
//!
//! 权威副本落库（`pgtier_meta.quarter_bounds`），进程内只做缓存与二分；
//! 随季滚动补足 2 季（`PRECREATE_AHEAD_QUARTERS`），不依赖业务方供数。

use crate::quarter::{id, Quarter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    pub quarter: Quarter,
    pub lo: i64,
    pub hi: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuarterBounds {
    rows: Vec<Bound>,
}

impl QuarterBounds {
    /// 从季清单构造（自动排序、去重、校验不重叠）。
    pub fn new(quarters: &[Quarter]) -> Self {
        let mut qs: Vec<Quarter> = quarters.to_vec();
        qs.sort();
        qs.dedup();
        let rows = qs
            .into_iter()
            .map(|quarter| {
                let (lo, hi) = quarter.bounds(id::BASE_EPOCH_SECS);
                Bound { quarter, lo, hi }
            })
            .collect();
        Self { rows }
    }

    /// 已落库的行（`audit --bounds` 用来比对库表与实测 `min/max(id)`）。
    pub fn rows(&self) -> &[Bound] {
        &self.rows
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 二分定位：返回 `lo <= id < hi` 的那一季。
    pub fn locate(&self, id: i64) -> Option<&Bound> {
        match self.rows.binary_search_by(|b| {
            if id < b.lo {
                std::cmp::Ordering::Greater
            } else if id >= b.hi {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }) {
            Ok(i) => self.rows.get(i),
            Err(_) => None,
        }
    }

    /// 季清单（用于拼 5 支装配的 `live` 集合）。
    pub fn quarters(&self) -> Vec<Quarter> {
        self.rows.iter().map(|b| b.quarter).collect()
    }

    /// 补齐到「当前季 + `ahead` 季」；只增不减（历史季保留，供窗口外点读与 ES 对账）。
    pub fn extend_to(&mut self, current: Quarter, ahead: u8) {
        let mut qs = self.quarters();
        let mut q = current;
        for _ in 0..=ahead {
            qs.push(q);
            q = q.next();
        }
        *self = QuarterBounds::new(&qs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extend_keeps_history() {
        let mut b = QuarterBounds::new(&[Quarter::parse("26q3").unwrap()]);
        b.extend_to(Quarter::parse("27q1").unwrap(), 2);
        let labels: Vec<String> = b.quarters().iter().map(|q| q.label()).collect();
        assert_eq!(labels, vec!["26q3", "27q1", "27q2", "27q3"]);
    }
}
