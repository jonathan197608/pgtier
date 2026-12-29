//! `duck repair` / `grants` / `health` / `alert`：修复与观测面。

use pgtier::Error;
use serde_json::json;

use crate::cli::{Alert, Grants, Health, Repair};

use super::emit;

pub fn repair(r: Repair, json_out: bool) -> Result<(), Error> {
    match r {
        Repair::Table { table } => {
            emit(
                json_out,
                &format!("将修 {table}：缺表/缺索引/壳未清空三类"),
                &json!({"table": table, "kinds": ["missing_table", "missing_index", "shell_not_zero"]}),
            );
            Err(Error::Todo(
                "repair table：三类探测与重建（随批次 2 接入）".into(),
            ))
        }
        Repair::Load {
            table,
            quarter,
            from_dir,
        } => {
            emit(
                json_out,
                &format!("将从 {from_dir} 重导 {table} {quarter}"),
                &json!({"table": table, "quarter": quarter, "from_dir": from_dir}),
            );
            Err(Error::Todo(
                "repair load：从 PV/S3 目录重导（随批次 3 接入）".into(),
            ))
        }
    }
}

pub fn grants(g: &Grants, json_out: bool) -> Result<(), Error> {
    emit(
        json_out,
        if g.print_sql {
            "将打印补齐 SQL（不执行）"
        } else {
            "将扫权限缺口并补齐"
        },
        &json!({"print_sql": g.print_sql, "roles": ["app_rw", "app_ro"]}),
    );
    Err(Error::Todo(
        "grants scan：读 pg_class/pg_authid 比对角色权限（随批次 1 接入）".into(),
    ))
}

pub fn health(h: &Health, json_out: bool) -> Result<(), Error> {
    if h.daily {
        return Err(Error::Todo(
            "health --daily：日报聚合（随批次 1 接入）".into(),
        ));
    }
    if h.watch {
        return Err(Error::Todo(
            "health --watch：30 s 循环采样（随批次 1 接入）".into(),
        ));
    }
    emit(
        json_out,
        "单次采样：主库/从库/片/PV/S3 五域",
        &json!({"interval_s": 30, "debounce": 3, "dedup_s": 900, "recover_ratio": 0.8}),
    );
    Err(Error::Todo("health：五域采样（随批次 1 接入）".into()))
}

pub fn alert(a: Alert, json_out: bool) -> Result<(), Error> {
    match a {
        Alert::Test { level } => {
            emit(
                json_out,
                &format!(
                    "将注入一条测试告警{}",
                    level
                        .as_deref()
                        .map(|l| format!("（{l}）"))
                        .unwrap_or_default()
                ),
                &json!({"injected": true, "level": level}),
            );
            Err(Error::Todo(
                "alert test：走告警通道注入（随批次 1 接入）".into(),
            ))
        }
        Alert::Status => {
            emit(
                json_out,
                "当前告警：无（骨架未接采样）",
                &json!({"firing": []}),
            );
            Ok(())
        }
        Alert::Silence { minutes, metric } => {
            emit(
                json_out,
                &format!(
                    "将静默 {minutes} 分钟{}",
                    metric
                        .as_deref()
                        .map(|m| format!("：{m}"))
                        .unwrap_or_default()
                ),
                &json!({"minutes": minutes, "metric": metric}),
            );
            Err(Error::Todo(
                "alert silence：写 alert_silence（随批次 1 接入）".into(),
            ))
        }
    }
}
