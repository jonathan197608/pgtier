//! `duck` 的命令层：与二进制分离，便于把同一套子命令同时装成 `duck` 与 `cargo-duck`。
//!
//! 两个 bin 都只有一行 `pgtier_cli::main_entry()`——不放两份 `main`，
//! 免得 `cargo` 因为同一文件被多个 target 引用而告警。

pub mod cli;
pub mod cmd;

use clap::Parser;

/// 统一入口：剥掉 `cargo duck` 传进来的同名子命令，再按 `Cli` 分发。
pub fn main_entry() {
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // `cargo duck ...` 会把子命令名当作 argv[1] 传进来，这里剥掉
    if args.len() > 1 && args[1] == "duck" {
        args.remove(1);
    }
    let cli = cli::Cli::parse_from(args);
    if let Err(e) = cmd::run(cli) {
        eprintln!("duck: {e}");
        std::process::exit(1);
    }
}
