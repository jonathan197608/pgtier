//! `id` 反解季（方案附录 A.2 `QUARTER_ID_BOUNDS`）。
//!
//! 雪花号形态 `time << 32 | seq`，其中 `time` 为**秒级 Unix 时间**。季包络：
//! `lo = (Q.start − 1_599_613_749) << 32`、`hi = (Q.end − 1_599_613_749) << 32`（左闭右开）。
//!
//! 两个必须守住的点：
//! - 反解**只解季**，不解到日/时——窗口内范围查询因此只有「在库 N 季」这一层；
//! - `BASE_EPOCH_SECS` 若首批实测表明高 32 位是毫秒，则改 `1_599_613_749_000`、`hi`
//!   同步，并且 `catalog refresh` 首跑必须用 `min/max(id)` 反解自证（`audit --bounds` 每日复核）。

use crate::quarter::{Quarter, QuarterBounds};

/// 雪花号时间基数（秒级）。改它必须同步 `quarter_bounds` 全表重算。
pub const BASE_EPOCH_SECS: i64 = 1_599_613_749;

/// 从 `id` 取时间（秒），不判季。
pub fn id_time_secs(id: i64) -> i64 {
    (id >> 32) + BASE_EPOCH_SECS
}

/// 从 `id` 取序列低位。
pub fn id_seq(id: i64) -> u32 {
    (id & 0xFFFF_FFFF) as u32
}

/// 反解季：落在包络内返回季，越界返回 `None`（调用方按窗口外处理）。
pub fn quarter_of(id: i64, bounds: &QuarterBounds) -> Option<Quarter> {
    bounds.locate(id).map(|b| b.quarter)
}

/// 单季包络（不依赖已落库的 `quarter_bounds`，用于 precreate / 试算）。
pub fn bounds_of(quarter: Quarter) -> (i64, i64) {
    quarter.bounds(BASE_EPOCH_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_roundtrip() {
        let q = Quarter::parse("26q3").unwrap();
        let (lo, _) = bounds_of(q);
        assert_eq!(id_time_secs(lo), q.start_secs());
        assert_eq!(id_seq(lo), 0);
    }

    #[test]
    fn locate_is_half_open() {
        let qs = vec![
            Quarter::parse("26q3").unwrap(),
            Quarter::parse("26q4").unwrap(),
        ];
        let b = QuarterBounds::new(&qs);
        let (lo3, hi3) = bounds_of(qs[0]);
        assert_eq!(quarter_of(lo3, &b), Some(qs[0]));
        assert_eq!(quarter_of(hi3 - 1, &b), Some(qs[0]));
        // 右端点属于下一季
        assert_eq!(quarter_of(hi3, &b), Some(qs[1]));
        assert_eq!(quarter_of(hi3 - 1 + 1, &b), Some(qs[1]));
        // 包络之外
        assert_eq!(quarter_of(lo3 - 1, &b), None);
    }
}
