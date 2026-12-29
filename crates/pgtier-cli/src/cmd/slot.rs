//! `duck slot`：建池与补格。建池是首跑唯一的重 DDL（≈970 条），必须幂等、可 dry-run。

use pgtier::Error;
use serde_json::json;

use crate::cli::Slot;

use super::emit;

/// 每叶 8 张季类表：7 槽（`qs0..qs6`）+ 1 迟到写壳（`qlate`）。
#[allow(dead_code)] // 供文档/测试引用；建池 DDL 落地后由生成器直接使用
pub const SLOTS: &[&str] = &["qs0", "qs1", "qs2", "qs3", "qs4", "qs5", "qs6", "qlate"];

pub fn run(s: Slot, json_out: bool) -> Result<(), Error> {
    match s {
        Slot::Build { table, dry_run } => {
            let target = table.unwrap_or_else(|| "<全部 A 类表>".into());
            if dry_run {
                emit(
                    json_out,
                    &format!("将建池：{target} × 8 张季类表（含 7 槽 + 1 迟到写壳）+ 每表索引"),
                    &json!({"action": "slot_build", "table": target, "tables_per_leaf": 8}),
                );
                return Ok(());
            }
            Err(Error::Todo(
                "slot build：DDL 生成器 + 幂等探测（随批次 2 接入）".into(),
            ))
        }
        Slot::Cycle { dry_run } => {
            if dry_run {
                emit(
                    json_out,
                    "将检查环内空槽：不足 EMPTY_SLOT_MIN=1 时补 1 张空壳回环",
                    &json!({"action": "slot_cycle", "min_empty": 1}),
                );
                return Ok(());
            }
            Err(Error::Todo(
                "slot cycle：空槽计数 + 补格（随批次 1 的 worker 接入）".into(),
            ))
        }
    }
}
