//! `pgtier` —— 进程内 PG v3 协议端点 + 季表网关。
//!
//! 对外只有两个函数（方案 §1.1「一处改造 + 一行设置」）：
//!
//! ```ignore
//! // 启动处：一行设置
//! let _gw = pgtier::install(pgtier::Config::from_env()?)?;   // PG_GATEWAY=off 时返回 None
//!
//! // db/src/lib.rs · connect_options()：约 6 行
//! let ep = pgtier::endpoint(readonly, historical);           // (host, port, bypass)
//! if !ep.bypass { /* 换成 pgtier 端点 */ }
//! ```
//!
//! 模块划分（详见 `docs/模块地图.md`）：
//! - [`endpoint`](mod@endpoint)：协议面（自持 v3 服务端，只绑 Unix socket）
//! - [`route`]：池级分派、5 支装配、按季区间复制与参数重编号
//! - [`quarter`]：`id` 反解季、槽池、manifest（`part_live` / `shell_zero`）
//! - [`write`](mod@write) / [`read`](mod@read)：写落壳 + 行促升、点读两态 + 片行组
//! - [`stats`]：访问统计、健康采样与三级告警
//! - [`meta`]：`pgtier_meta` / `pgtier_stats` 的权威表
//! - [`pv`] / [`s3`]：PV 预算与淘汰、S3 归档与生命周期
//! - [`worker`]：`duck worker` 的流水集合（一次一张、可重放）

pub mod conf;
pub mod config;
pub mod endpoint;
pub mod error;
pub mod meta;
pub mod pv;
pub mod quarter;
pub mod read;
pub mod route;
pub mod s3;
pub mod stats;
pub mod worker;
pub mod write;

pub use conf::Tuning;
pub use config::{Class, Config, Deploy, Switch};
pub use endpoint::{endpoint, Endpoint};
pub use error::{Error, ErrorKind, PgError};

/// 网关实例。持有内置面调优与业务面配置，进程内单例（由 `install` 装配）。
#[derive(Debug, Clone)]
pub struct Gateway {
    pub tuning: Tuning,
    pub config: Config,
    pub deploy: Deploy,
}

impl Gateway {
    pub fn schema(&self) -> &str {
        &self.config.schema
    }
}

/// 装配网关。`PG_GATEWAY=off` 时返回 `None`，业务侧保持原 PG 连接，零副作用。
pub fn install(conf: Config) -> Result<Option<Gateway>, Error> {
    match conf.deploy.switch {
        Switch::Off => {
            log::info!("pgtier: PG_GATEWAY=off，不装配端点");
            Ok(None)
        }
        Switch::On => {
            let deploy = conf.deploy.clone();
            Ok(Some(Gateway {
                tuning: Tuning::default(),
                config: conf,
                deploy,
            }))
        }
    }
}
