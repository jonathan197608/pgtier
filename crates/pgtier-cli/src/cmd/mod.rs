//! 子命令实现。骨架阶段的口径：
//! - 能做的（`worker`、`verify status`、`audit --quick`）真做；
//! - 不能做的返回 `Todo` 并**明确写出缺什么**，绝不静默成功（运维面最重要的性质）。

mod audit;
mod ops;
mod probe;
mod quarter;
mod sink;
mod slot;
mod worker;

use crate::cli::{Cli, Cmd};

/// 统一入口。
pub fn run(cli: Cli) -> Result<(), pgtier::Error> {
    match cli.cmd {
        Cmd::Probe(a) => probe::probe(&a, cli.json),
        Cmd::Catalog(c) => probe::catalog(c, cli.json),
        Cmd::Slot(s) => slot::run(s, cli.json),
        Cmd::Quarter(q) => quarter::run(q, cli.json),
        Cmd::Sink(s) => sink::sink(s, cli.json),
        Cmd::Tier(t) => sink::tier(t, cli.json),
        Cmd::Audit(a) => audit::audit(&a, cli.json),
        Cmd::Worker(w) => worker::run(w, cli.json),
        Cmd::Repair(r) => ops::repair(r, cli.json),
        Cmd::Grants(g) => ops::grants(&g, cli.json),
        Cmd::Verify(v) => audit::verify(v, cli.json),
        Cmd::Health(h) => ops::health(&h, cli.json),
        Cmd::Alert(a) => ops::alert(a, cli.json),
    }
}

/// `--json` 的两种输出形状。骨架期统一走人读 + JSON 双通道，不引第三方报表库。
pub(crate) fn emit(json: bool, human: &str, payload: &serde_json::Value) {
    if json {
        println!("{payload}");
    } else {
        println!("{human}");
    }
}
