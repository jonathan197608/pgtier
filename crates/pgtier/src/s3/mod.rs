//! S3 归档层：**唯一不可删的副本**，留 10 年（40 季），只作灾备与 restage 源，
//! 不参与在线查询（方案 §2.6 / §4.4）。
//!
//! 配额：稳态 ≈2.3 TB、峰值 ≈2.6 TB、配额 4 TB；上行 ≤3.8 MB/s（不占锁、不占业务带宽）。

use crate::conf::Tuning;
use crate::quarter::Quarter;

/// 对象键：(表, 季, 片号, `seq`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartKey {
    pub table: String,
    pub quarter: Quarter,
    pub part_no: u32,
    pub seq: u8,
}

impl PartKey {
    /// `parts/<表>/<季>/<片号>/seq_<n>.parquet`
    pub fn object_key(&self) -> String {
        format!(
            "parts/{}/{}/{}/seq_{}.parquet",
            self.table,
            self.quarter.label(),
            self.part_no,
            self.seq
        )
    }
}

/// 保留策略：按年计，与在库窗口解耦；到期删整季前缀（只影响归档，不参与下沉判据）。
#[derive(Debug, Clone, Copy)]
pub struct Retention {
    pub keep_years: u8,
}

impl Retention {
    pub fn from_tuning(t: &Tuning) -> Self {
        Self {
            keep_years: t.s3_keep_years,
        }
    }

    /// 到期判据：`current.age(quarter) > keep_years * 4`。
    ///
    /// 用量严格大于：一个季保留整 40 季（10 年），第 41 季才删前缀——
    /// 这样「留 10 年」不会因为 `>=` 少留一个季。
    pub fn expired(&self, quarter: Quarter, current: Quarter) -> bool {
        quarter.age(&current) > (self.keep_years as i32) * 4
    }

    /// 整季前缀（删就删这一层）。
    pub fn quarter_prefix(table: &str, quarter: Quarter) -> String {
        format!("parts/{}/{}/", table, quarter.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_shape() {
        let k = PartKey {
            table: "t_main".into(),
            quarter: Quarter::parse("26q3").unwrap(),
            part_no: 7,
            seq: 1,
        };
        assert_eq!(k.object_key(), "parts/t_main/26q3/7/seq_1.parquet");
    }

    #[test]
    fn expiry_is_forty_quarters() {
        let r = Retention { keep_years: 10 };
        let cur = Quarter::parse("36q3").unwrap();
        assert!(r.expired(Quarter::parse("26q2").unwrap(), cur));
        assert!(!r.expired(Quarter::parse("26q3").unwrap(), cur));
    }
}
