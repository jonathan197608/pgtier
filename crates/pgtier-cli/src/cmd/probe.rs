//! `duck probe` / `duck catalog`：前置条件与目录。

use pgtier::Error;
use serde_json::json;

use crate::cli::{Catalog, Probe};

use super::emit;

pub fn probe(a: &Probe, json: bool) -> Result<(), Error> {
    match a.target.as_str() {
        "pg" | "catalog" => Err(Error::Todo(
            "probe pg：主库/备份库连通 + 版本 + 角色权限（需 sqlx 连接，随批次 1 接入）".into(),
        )),
        "preflight" => Err(Error::Todo(
            "probe preflight：外键引用 55 张源表拦截、大对象列、触发器（前置校验，随批次 2 接入）"
                .into(),
        )),
        other => {
            emit(
                json,
                &format!("未知探测目标：{other}（可选 pg / catalog / preflight）"),
                &json!({"error": "unknown target", "target": other}),
            );
            Ok(())
        }
    }
}

pub fn catalog(c: Catalog, _json: bool) -> Result<(), Error> {
    match c {
        Catalog::Refresh { bounds } => {
            let what = if bounds {
                "目录 + quarter_bounds"
            } else {
                "目录"
            };
            Err(Error::Todo(format!(
                "catalog refresh：{what} 需扫描 55 张源表的列定义与 26 张 A 类表的 min(id)，随批次 2 接入"
            )))
        }
    }
}
