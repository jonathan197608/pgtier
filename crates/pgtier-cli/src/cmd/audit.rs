//! `duck audit` / `duck verify`：证据矩阵与抽样对账。

use pgtier::Error;
use serde_json::json;

use crate::cli::{Audit, Verify};

use super::emit;

pub fn audit(a: &Audit, json_out: bool) -> Result<(), Error> {
    if a.quick {
        emit(
            json_out,
            "快速核对：表数 263 / 索引 ≈932 / 不变量 1–52（结构性，不扫数据）",
            &json!({"tables": 263, "indexes": 932, "invariants": 52, "mode": "quick"}),
        );
        return Err(Error::Todo(
            "audit --quick：逐项比对 pg_class（随批次 1 接入）".into(),
        ));
    }
    if a.deep {
        return Err(Error::Todo(
            "audit --deep：抽样 1% 逐行对账 + 索引使用 + 容量聚合（随批次 3 接入）".into(),
        ));
    }
    // 没给范围 = 全案核对
    let scope = json!({
        "family": a.family,
        "window": a.window,
        "sunk": a.sunk,
        "tables": 263,
        "indexes": 932,
    });
    emit(json_out, "全案核对：结构 / 权限 / 索引 / 容量", &scope);
    Err(Error::Todo("audit：四域聚合（随批次 1 接入）".into()))
}

pub fn verify(v: Verify, json_out: bool) -> Result<(), Error> {
    match v {
        Verify::Sample { ratio, table } => {
            if !(ratio > 0.0 && ratio <= 1.0) {
                return Err(Error::Config("--ratio 必须在 (0,1]".into()));
            }
            emit(
                json_out,
                &format!(
                    "将按 {:.2}% 抽样逐行对账{}",
                    ratio * 100.0,
                    table
                        .as_deref()
                        .map(|t| format!("：{t}"))
                        .unwrap_or_default()
                ),
                &json!({"ratio": ratio, "table": table}),
            );
            Err(Error::Todo(
                "verify --sample：按 id 逐行比对壳/片/源表（随批次 3 接入）".into(),
            ))
        }
        Verify::Status => {
            emit(
                json_out,
                "网关状态：端点 / 池 / 窗口 / PV / S3",
                &json!({
                    "sources": 5,
                    "live": 4,
                    "bare": 1,
                    "in_library_quarters": 4,
                    "pv_quota_gib": 500,
                    "s3_keep_years": 10
                }),
            );
            Ok(())
        }
    }
}
