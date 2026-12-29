//! `duck quarter`：绑定、计划、翻季、季龄扫描。

use pgtier::quarter::{Quarter, Slot, SlotName};
use pgtier::Error;
use serde_json::json;

use crate::cli::Quarter as Sub;

use super::emit;

pub fn run(q: Sub, json_out: bool) -> Result<(), Error> {
    match q {
        Sub::Bind {
            quarter,
            slot,
            table,
        } => {
            let qq = Quarter::parse(&quarter)
                .ok_or_else(|| Error::Config(format!("季名不合法：{quarter}（应形如 26q3）")))?;
            // 槽名里的表名是该槽真正所属的表；`--table` 只用于交叉校验
            let tname = table
                .clone()
                .or_else(|| slot.rsplit_once('_').map(|(t, _)| t.to_string()))
                .ok_or_else(|| Error::Config(format!("槽名不合法：{slot}（应形如 t_main_qs3）")))?;
            let nm = SlotName::parse(&slot, &tname)
                .ok_or_else(|| Error::Config(format!("槽名不合法：{slot}（应形如 t_main_qs3）")))?;
            emit(
                json_out,
                &format!("将把 {} 绑到槽 {}", qq.label(), nm.name()),
                &json!({"quarter": qq.label(), "slot": nm.name(), "state": "pending"}),
            );
            Err(Error::Todo(
                "quarter bind：写 slot_map 一行 + 单事务改绑（随批次 2 接入）".into(),
            ))
        }
        Sub::Plan { verify } => {
            if verify {
                Err(Error::Todo(
                    "quarter plan --verify：环内空槽、出窗季、表数预算、索引数核对".into(),
                ))
            } else {
                emit(
                    json_out,
                    "窗口 = 当季 −4..−1（含当季共 5 支：4 张 live 季表 + 1 支 FROM ONLY 源表）",
                    &json!({"live": 4, "bare": 1, "sources": 5}),
                );
                Ok(())
            }
        }
        Sub::Sink { dry_run } => {
            if dry_run {
                emit(
                    json_out,
                    "将扫季龄 ≥ N 的季进下沉队列（N 默认 4）",
                    &json!({"action": "quarter_sink", "n": 4}),
                );
                Ok(())
            } else {
                Err(Error::Todo(
                    "quarter sink：季龄扫描（随批次 3 接入）".into(),
                ))
            }
        }
        Sub::Live { dry_run } => {
            if dry_run {
                emit(
                    json_out,
                    "将翻当季壳 live（零 DDL、幂等；出窗季先沉再翻）",
                    &json!({"action": "quarter_live", "ddl": false}),
                );
                Ok(())
            } else {
                Err(Error::Todo(
                    "quarter live：改 slot_map.state=live（随批次 2 接入）".into(),
                ))
            }
        }
    }
}

/// 槽常量给文档与测试引用。
#[allow(dead_code)]
pub fn slot_names(table: &str) -> Vec<String> {
    (0..7u8)
        .map(|i| SlotName::new(table, Slot::Qs(i)).name())
        .chain(std::iter::once(SlotName::new(table, Slot::QLate).name()))
        .collect()
}
