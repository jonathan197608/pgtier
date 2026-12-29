# pgtier

[![CI](https://github.com/jonathan197608/pgtier/actions/workflows/ci.yml/badge.svg)](https://github.com/jonathan197608/pgtier/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/pgtier.svg)](https://crates.io/crates/pgtier)
[![docs.rs](https://docs.rs/pgtier/badge.svg)](https://docs.rs/pgtier)
[![license](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

PostgreSQL 协议级**季表网关**：把「按季切表 + 季化下沉」做成对业务透明的中间件。

- 业务侧零改动：进程内起一个 PG v3 端点（只绑 Unix socket、不占 TCP 端口），
  `connect_options()` 换 host/port 即可；`PG_GATEWAY=off` 一键回退旧行为。
- 写只落壳、行级促升；读两态（壳活行 → 返回 / 未命中读片）；点读直达。
- 运维只有一个二进制 `duck`（也能以 `cargo duck` 调用，共用同一份 `main`）。

## 目录

```
crates/
  pgtier-guard/   纯 SQL 分析内核（不持连接、不改写）：语句形状 + 注入分级 + 指纹
  pgtier/         网关本体：协议端点、路由、季/槽/manifest、读写路径、PV/S3、worker
  pgtier-cli/     duck：建池 / 翻季 / 下沉 / 审计 / 修复 / 授权扫描
docs/             模块地图与不变量对照
integration/      host_app 接入示例（约 6 行）
```

## 安装

```bash
cargo install pgtier-cli          # 装出 duck / cargo-duck 两个入口
```

库用法（`pgtier-guard` 可单独使用，不拉网关依赖）：

```toml
[dependencies]
pgtier = "0.1"
pgtier-guard = "0.1"
```

## 快速开始

```bash
cargo build                      # 依赖与宿主项目同版本线（sqlx 0.8 / sqlparser 0.51）
cargo test                       # 单测：季换算、参数重编号、5 支装配、PV 预算、S3 保留期

# 业务进程内装配（一行）
export PG_GATEWAY=on
export PGTIER_CONF='{"schema":"app","app_role":"app_all","families":["t_main","t_aux"]}'

# 运维面
duck probe preflight             # 前置校验（外键/大对象/触发器）
duck slot build --dry-run        # 首跑建池：每叶 8 张季类表 + 索引（≈970 条 DDL）
duck quarter plan --verify       # 窗口 = 当季 −4..−1（4 张 live + 1 支 FROM ONLY 源表）
duck worker --once --job plan    # 每日 03:00：体量、空槽、队列、表数预算
```

## 设计要点（判据速查）

| 主题 | 口径 |
| --- | --- |
| 写路径 | 写恒落壳；存量行壳未命中即同事务促升；`state` 只决定基线在源表/槽/片 |
| 促升唯一性 | 源表靠 `DELETE … RETURNING`、片靠 `INSERT … ON CONFLICT DO NOTHING` + 唯一索引 |
| 读装配 | 恒 5 支（4 张 `live` 季表 + 1 支 `FROM ONLY <源表>`），不按空裁剪 |
| 清空门 | G2 全片 `completed` → G1 `stats` 零写 → G3 锁内成对核对；`exported` 只是暂存态 |
| 上传 | 上传挡清空、不挡读写；超 `PV_UPLOAD_LAG_HOURS` 报 P1 且该表不清空 |
| 下沉 | 季龄 ≥ N（N=4，上限 6、只能下调）；一次一张；两级流水、清空串行 |
| PV | 片区 500 GB / 淘汰线 0.90 → 停手 0.80 / `.tmp` 90 GB / 硬门 160 GB |
| 错误码 | 永久 `0A000`+`HINT permanent`、瞬态 `53100`；两族都不返空集、都带 `DETAIL` |
| S3 | 唯一不可删副本，留 10 年（40 季），只作灾备与 restage 源 |

## 当前进度

骨架阶段：`pgtier-guard` 与 `pgtier` 的协议面、路由、季/槽/manifest、PV/S3 预算已成；
读写路径的 SQL 与文件流水、`duck` 的 DDL/导出执行尚未落地——这些子命令会明确返回
`todo: …`（不静默成功），随批次 2/3 接入。`cargo test` 26 + 9 项全绿。

## 发布

- 版本号在 `Cargo.toml` 的 `[workspace.package]`；三个 crate 同版本同步发。
- 打 tag `v0.1.0` 触发 `.github/workflows/release.yml`，按 `pgtier-guard → pgtier → pgtier-cli`
  顺序发布（后一环要等前一环索引可见，工作流里带重试）。
- 仓库需配置 secret `CARGO_REGISTRY_TOKEN`；`crates-io` environment 建议加 required reviewers。
- 手动触发时勾 `dry_run` 只校验不上传。

## 许可

Apache-2.0，见 [LICENSE](LICENSE)。
