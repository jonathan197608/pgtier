# 接入 host_app（约 6 行）

只动两个文件：**启动处一行** + **`db/src/lib.rs::connect_options()` 约 6 行**。
其余业务代码零改动（`PG_GATEWAY=off` 时行为与今天完全一致）。

## 1. 启动处（一行）

```rust
// main.rs，在建立任何连接池之前
let _pgtier = pgtier::install(pgtier::Config::from_env()?)?;   // off 时返回 None
```

`Config::from_env()` 读 `PGTIER_CONF`（内联 JSON 或文件路径）+ `PG_*` 环境变量。

## 2. db/src/lib.rs::connect_options()

```rust
pub fn connect_options(readonly: bool, historical: bool) -> PgConnectOptions {
    let ep = pgtier::endpoint(readonly, historical);        // ① 取端点（host, port, bypass）
    if !ep.bypass {                                         // ② off 时走原逻辑
        return PgConnectOptions::new()
            .host(&ep.host)                                 // ③ 换成 Unix socket 目录
            .port(ep.port)                                  // ④ 5432（socket 文件名固定）
            .database(...)
            .username(...);
    }
    /* 原实现，一字不改 */
}
```

## 3. 上线顺序

| 批次 | 打开什么 | 回退 |
| --- | --- | --- |
| 1 | `PG_GATEWAY=on`、`SQLI_CHECK=on`（①②③④） | `PG_GATEWAY=off` 立即回退 |
| 2 | `PG_QUARTER_SPLIT=on`（⑤ 建壳、落表） | 同上，只限批次 1–2 |
| 3 | ⑥ 季化 + 首轮下沉（不可用开关回退，靠 `--force --reason` 与 repair） | — |

> 批次 3 起没有「一键关掉」的退路，所以开工门是本地验收清单全闭环 + 离线对账（`oracle` / `wt`）
> 断言 0 失败；这不是流程仪式，是清空之后确实没有第二条路。

## 4. 本地自测（不连云）

```bash
cargo run -p pgtier-cli --bin duck -- probe pg          # 连本地 PG
cargo run -p pgtier-cli --bin duck -- slot build --dry-run
cargo run -p pgtier-cli --bin duck -- quarter plan --verify
```

`cargo duck ...` 与 `duck ...` 等价（前者的 `duck` 子命令名会被剥掉）。
