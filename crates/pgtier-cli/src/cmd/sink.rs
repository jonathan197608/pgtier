//! `duck sink` / `duck tier`：单表推进与片级下沉/恢复。

use pgtier::Error;
use serde_json::json;

use crate::cli::{Sink, Tier};

use super::emit;

pub fn sink(s: Sink, json_out: bool) -> Result<(), Error> {
    match s {
        Sink::Next { dry_run } => {
            if !dry_run {
                return Err(Error::Todo(
                    "sink next：按「冷行余额 → 体量」取下一张（随批次 3 接入）".into(),
                ));
            }
            emit(
                json_out,
                "将按排队序取下一张：先清冷行余额，再按体量升序",
                &json!({"order": ["cold_rows", "size"]}),
            );
            Ok(())
        }
        Sink::Table {
            table,
            force,
            reason,
        } => {
            if force && reason.is_none() {
                return Err(Error::Config(
                    "--force 必须带 --reason（唯一人工出口）".into(),
                ));
            }
            emit(
                json_out,
                &format!("将推进 {table}{}", if force { "（人工放行）" } else { "" }),
                &json!({"table": table, "force": force, "reason": reason}),
            );
            Err(Error::Todo(
                "sink table：导出 → 零写证明 → 上传 → 秒级清空（随批次 3 接入）".into(),
            ))
        }
        Sink::Status { table } => {
            emit(
                json_out,
                &format!("{table}：进度需读 manifest 与 slot_map"),
                &json!({"table": table}),
            );
            Err(Error::Todo(
                "sink status：读 manifest（part_live/shell_zero）与 slot_map.state".into(),
            ))
        }
    }
}

pub fn tier(t: Tier, json_out: bool) -> Result<(), Error> {
    match t {
        Tier::Sink { table, dry_run } => {
            if dry_run {
                emit(
                    json_out,
                    "将按片导出 → 校验 → 上传 completed → 秒级清空（一张表串行）",
                    &json!({"table": table, "pipeline": ["export", "verify", "upload", "truncate"]}),
                );
                Ok(())
            } else {
                Err(Error::Todo(
                    "tier sink：片级两点提交 + 秒级 TRUNCATE（随批次 3 接入）".into(),
                ))
            }
        }
        Tier::Restore {
            table,
            quarter,
            part,
        } => {
            emit(
                json_out,
                &format!("将从 PV/S3 恢复 {table} {quarter} 片"),
                &json!({"table": table, "quarter": quarter, "part": part}),
            );
            Err(Error::Todo(
                "tier restore：restage 拉回 PV + 注册 manifest（随批次 3 接入）".into(),
            ))
        }
        Tier::Plan { verify } => {
            if verify {
                Err(Error::Todo(
                    "tier plan --verify：片数、片大小、seq 余量、槽位形态核对".into(),
                ))
            } else {
                emit(
                    json_out,
                    "判据：季龄 ≥ N（N 默认 4，上限 6、只能下调）；一次一张",
                    &json!({"n": 4, "one_at_a_time": true}),
                );
                Ok(())
            }
        }
    }
}
