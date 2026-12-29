//! 协议面：自持 PG v3 服务端，只绑 Unix socket（方案 §1.2）。
//!
//! 边界：
//! - 只绑 `/tmp/pgtier/.s.PGSQL.5432`（`socket_dir` 可配），**不监听任何 TCP 端口**；
//! - `Startup` 与认证原样转发；扩展协议 `Parse/Bind/Describe/Execute/Close/Sync`、
//!   `CopyIn/CopyOut`、`NoticeResponse`/`ReadyForQuery` 状态机在 [`server`] 里逐帧推进；
//! - 业务侧只改 host/port：`.host("/tmp/pgtier").port(5432)`。
//!
//! 骨架阶段：帧读写与 Startup 解析是**可用**的，逐帧转发已打通（等价于透明代理，
//! 批次 1 的形态）；改写挂点见 [`crate::route::rewrite`]。

pub mod frame;
pub mod server;
pub mod startup;

pub use frame::{read_frame, write_frame, Frame};
pub use startup::{read_startup, Startup};

/// 业务侧拿到的东西：`host`（socket 目录或原 PG 主机）、`port`、`bypass`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    /// `true` 时业务保持原 `PG_HOST/PG_PORT`（备份库、旁路通道、网关关闭）
    pub bypass: bool,
}

impl Endpoint {
    pub fn bypassed(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            bypass: true,
        }
    }
}

/// 计算某一类池该连哪里（方案 §1.1 表格里的 `bypass` 判定）。
///
/// * `readonly`：ro 池；
/// * `historical`：`PG_DB_HIS`（备份库）——旁路，不经代理。
pub fn endpoint(readonly: bool, historical: bool) -> Endpoint {
    let socket_dir = std::env::var("PGTIER_SOCKET_DIR").unwrap_or_else(|_| "/tmp/pgtier".into());
    match (historical, std::env::var("PG_GATEWAY").as_deref()) {
        (true, _) => Endpoint::bypassed(std::env::var("PG_HOST").unwrap_or_default(), 5432),
        (false, Ok("off")) => {
            Endpoint::bypassed(std::env::var("PG_HOST").unwrap_or_default(), 5432)
        }
        _ => {
            // ro 与 rw 共用同一个端点，池级分派在服务端做（语句层不判读写）
            let _ = readonly;
            Endpoint {
                host: socket_dir,
                port: 5432,
                bypass: false,
            }
        }
    }
}
