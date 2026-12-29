//! `duck worker`：跑一条流水（`--once` 供 cron / CronJob）。

use pgtier::worker::{run_once, Job};
use pgtier::Error;
use serde_json::json;

use crate::cli::Worker;

use super::emit;

pub fn run(w: Worker, json_out: bool) -> Result<(), Error> {
    let job = match w.job.as_deref() {
        Some(name) => Job::parse(name)
            .ok_or_else(|| Error::Config(format!("未知流水：{name}")))?,
        None => {
            return Err(Error::Config(
                "worker 需要 --job（可选 slot_build|slot_cycle|quarter_live|quarter_sink|delta_merge|plan|audit|part_compact|s3_lifecycle）"
                    .into(),
            ))
        }
    };

    if !w.once {
        return Err(Error::Todo(
            "worker 常驻模式（按 CRON 表排程）随批次 1 接入；当前只支持 --once".into(),
        ));
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(Error::Io)?;

    let gw = pgtier::Config::from_env()
        .and_then(pgtier::install)?
        .ok_or_else(|| {
            Error::Config("PG_GATEWAY=off：worker 不启动（需要 PG_GATEWAY=on）".into())
        })?;

    let report = rt.block_on(run_once(job, &gw))?;
    emit(
        json_out,
        &format!(
            "{}：推进 {} 个对象，跳过 {} 个",
            report.job,
            report.advanced.len(),
            report.skipped.len()
        ),
        &json!({
            "job": report.job,
            "advanced": report.advanced,
            "skipped": report.skipped,
        }),
    );
    Ok(())
}
