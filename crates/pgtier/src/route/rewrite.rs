//! 改写：按季区间复制 + 内部语句参数重编号（参数重编号口径）。
//!
//! 硬约束（协议级，见本地对照实现）：
//! - 一条客户端语句展开成 k 条内部语句后，**每条内部语句只写自己引用的参数**，
//!   按引用顺序重排为 `$1..$m`（`m ≤ 原 k`）；
//! - `Bind` 由网关重编，只转发被引用的那 `m` 个原值，顺序与内部语句一致；
//! - **不用「恒真占位」保留原 `$n`**：占位会改动谓词与类型推断，还要为每个未引用参数
//!   造一个合法值，比重编更脆。
//!
//! 不变量：`RowDescription` 恒不变（列集来自源表定义，季表逐列相同）；
//! 不按行拆条、不读结果集、不改语义。

use crate::quarter::{Quarter, Slot, SlotName};

/// 一条内部语句：重编号后的 SQL + 该语句引用的原始参数下标（1-based，按出现顺序去重）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InternalStmt {
    pub sql: String,
    pub params: Vec<u32>,
}

/// 一次改写的产物：内部语句 + 会话级缓存键（指纹）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewritePlan {
    pub statements: Vec<InternalStmt>,
    pub fingerprint: [u8; 32],
}

impl RewritePlan {
    /// 内部语句条数（窗口内读恒为 5 支；写恒为 1 条 + 可能的促升语句）。
    pub fn len(&self) -> usize {
        self.statements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.statements.is_empty()
    }
}

/// 参数重编号：把 `$n`（`n ∈ used`）按首次出现顺序映射到 `$1..$m`。
///
/// 返回 `(新 SQL, 映射后的参数顺序)`；`used` 里未被 SQL 引用的参数会被丢掉——
/// 这正是「只下发被引用参数」的口径，`Bind` 必须按返回值携带。
pub fn renumber_params(sql: &str, used: &[u32]) -> (String, Vec<u32>) {
    let mut out = String::with_capacity(sql.len());
    let mut order: Vec<u32> = Vec::new();
    let bytes: Vec<char> = sql.chars().collect();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c == '$' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            let mut n = String::new();
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                n.push(bytes[j]);
                j += 1;
            }
            let old: u32 = n.parse().unwrap_or(0);
            if used.contains(&old) {
                let pos = match order.iter().position(|x| *x == old) {
                    Some(p) => p,
                    None => {
                        order.push(old);
                        order.len() - 1
                    }
                };
                out.push('$');
                out.push_str(&(pos + 1).to_string());
                i = j;
                continue;
            }
            // 未被引用的参数：整段丢弃（不造占位值），交给调用方核对
            i = j;
            continue;
        }
        out.push(c);
        i += 1;
    }
    (out, order)
}

/// 窗口内读的 5 支来源：`N` 张 `live` 季表 + 1 支 `FROM ONLY <源表>`，**恒 5 支、不按空裁剪**。
///
/// 为什么不裁空：源表结构性零写之后，继承扫描会白带 8 张子表（其中 3 张空），
/// 多 2 支规划、还把 `sunk` 表拖进扫描；显式列 5 支既便宜又稳定（≈0.07 ms）。
pub fn live_sources(schema: &str, table: &str, live: &[(Quarter, u8)]) -> Vec<String> {
    let mut v: Vec<String> = live
        .iter()
        .map(|(_, slot)| {
            let name = SlotName::new(table, Slot::Qs(*slot)).name();
            format!("{schema}.{name}")
        })
        .collect();
    v.push(format!("ONLY {schema}.{table}"));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renumber_drops_unused_and_compacts() {
        let (sql, order) = renumber_params("select * from t where a = $2 and b = $5", &[2, 5]);
        assert_eq!(sql, "select * from t where a = $1 and b = $2");
        assert_eq!(order, vec![2, 5]);
    }

    #[test]
    fn renumber_is_idempotent_for_repeated_params() {
        // 按首次出现顺序重排：$3 先出现 → $1，$1 后出现 → $2
        let (sql, order) = renumber_params("select $3, $3, $1", &[1, 3]);
        assert_eq!(sql, "select $1, $1, $2");
        assert_eq!(order, vec![3, 1]);
    }

    #[test]
    fn renumber_discards_param_not_in_used() {
        let (sql, order) = renumber_params("select $1, $2", &[1]);
        assert_eq!(sql, "select $1, ");
        assert_eq!(order, vec![1]);
    }

    #[test]
    fn five_sources_are_always_five() {
        let live = vec![
            (Quarter::parse("26q3").unwrap(), 0u8),
            (Quarter::parse("26q4").unwrap(), 1),
            (Quarter::parse("27q1").unwrap(), 2),
            (Quarter::parse("27q2").unwrap(), 3),
        ];
        let v = live_sources("app", "t_main", &live);
        assert_eq!(v.len(), 5);
        assert_eq!(v[0], "app.t_main_qs0");
        assert_eq!(v[4], "ONLY app.t_main");
    }
}
