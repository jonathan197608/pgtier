//! 槽池命名与解析。
//!
//! 一次建池、此后零建表：每张 A 类源表 `7 槽 + 1 迟到写壳`（方案 §2.4）。
//! - 槽名只由「已登记 class 源表名 + 固定后缀」生成，**季不进表名**；
//! - 延迟位与空槽是同一种对象，靠 `pgtier_meta.slot_map.state` 区分，不靠表名。

use std::fmt;

/// 槽的两形态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// 环内槽 `_qs0 … _qs6`
    Qs(u8),
    /// 迟到写壳 `_qlate`（槽已归还的季，写落这里）
    QLate,
}

impl Slot {
    pub fn suffix(&self) -> String {
        match self {
            Slot::Qs(k) => format!("_qs{k}"),
            Slot::QLate => "_qlate".to_string(),
        }
    }
}

/// 完整表名 = 源表 + 槽后缀。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotName {
    pub table: String,
    pub slot: Slot,
}

impl SlotName {
    pub fn new(table: impl Into<String>, slot: Slot) -> Self {
        Self {
            table: table.into(),
            slot,
        }
    }

    pub fn name(&self) -> String {
        format!("{}{}", self.table, self.slot.suffix())
    }

    /// 从表名反解：必须是「已登记源表 + 合法后缀」。
    pub fn parse(name: &str, table: &str) -> Option<Self> {
        let suffix = name.strip_prefix(table)?;
        let slot = if suffix == "_qlate" {
            Slot::QLate
        } else {
            let k: u8 = suffix.strip_prefix("_qs")?.parse().ok()?;
            if k > 6 {
                return None;
            }
            Slot::Qs(k)
        };
        Some(Self {
            table: table.to_string(),
            slot,
        })
    }

    pub fn is_late(&self) -> bool {
        matches!(self.slot, Slot::QLate)
    }
}

impl fmt::Display for SlotName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

/// 一张 A 类源表的全部槽（`pool` = `SLOT_POOL_SIZE`，默认 7）。
pub fn slots_of(table: &str, pool: u8) -> Vec<SlotName> {
    let mut v: Vec<SlotName> = (0..pool)
        .map(|k| SlotName::new(table, Slot::Qs(k)))
        .collect();
    v.push(SlotName::new(table, Slot::QLate));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let n = SlotName::new("t_main", Slot::Qs(3));
        assert_eq!(n.name(), "t_main_qs3");
        assert_eq!(SlotName::parse("t_main_qs3", "t_main"), Some(n));

        let late = SlotName::new("t_main", Slot::QLate);
        assert_eq!(SlotName::parse("t_main_qlate", "t_main"), Some(late));
    }

    #[test]
    fn rejects_foreign_or_out_of_range() {
        assert!(SlotName::parse("t_main_qs9", "t_main").is_none());
        assert!(SlotName::parse("other_qs1", "t_main").is_none());
    }

    #[test]
    fn pool_is_seven_plus_late() {
        assert_eq!(slots_of("t_main", 7).len(), 8);
    }
}
