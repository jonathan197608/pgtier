//! 端点主体：`UnixListener` 接受连接，逐帧转发到上游，改写挂点留给 [`crate::route`]。
//!
//! 骨架阶段的行为（有意如此）：
//! 1. 读 `Startup`，把原始字节转发给上游（认证、`options`、`application_name` 都不动）；
//! 2. 之后进入**逐帧透传**：一条 `select!` 循环同时推进两个方向；
//! 3. `Parse` / `Bind` 帧在 [`intercept_client_frame`] 处留了钩子——落季、促升、五支装配
//!    都在那里发生，当前返回 `Pass`。
//!
//! 为什么先做透传：批次 1（①②③④）上线时网关还不改 SQL，透传即可放量；
//! 改写随批次 2 的 `PG_QUARTER_SPLIT` 一起打开，便于 `on/off` 逐行对比。

use std::sync::Arc;

use tokio::io::AsyncWriteExt;
use tokio::net::{TcpStream, UnixListener, UnixStream};

use crate::endpoint::frame::{forward_frame, read_frame, write_frame, Frame};
use crate::endpoint::startup::read_startup;
use crate::error::Error;
use crate::Gateway;

/// 拦截决策：`Pass` 原样转发，`Block` 直接回错误帧（两族错误码）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intercept {
    Pass,
    /// 回 `ErrorResponse`：`(sqlstate, detail, hint)`
    Block {
        sqlstate: String,
        detail: String,
        hint: String,
    },
}

/// `Parse`/`Bind` 的改写挂点（方案 §3.4）。骨架返回 `Pass`。
pub fn intercept_client_frame(_gw: &Gateway, _frame: &Frame) -> Intercept {
    Intercept::Pass
}

/// 监听 `<socket_dir>/.s.PGSQL.5432` 并服务到进程结束。
pub async fn serve(gw: Arc<Gateway>) -> Result<(), Error> {
    let dir = gw.deploy.socket_dir.clone();
    std::fs::create_dir_all(&dir)?;
    let path = format!("{dir}/.s.PGSQL.5432");
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    log::info!("pgtier 端点已就绪: {path}");

    loop {
        let (client, _addr) = listener.accept().await?;
        let gw = gw.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_conn(gw, client).await {
                log::warn!("pgtier 连接结束: {e}");
            }
        });
    }
}

async fn handle_conn(gw: Arc<Gateway>, mut client: UnixStream) -> Result<(), Error> {
    loop {
        let startup = match read_startup(&mut client).await? {
            Some(s) => s,
            None => return Ok(()),
        };

        // SSL / GSSENC：Unix socket 上不需要 TLS，回 'N' 让客户端继续明文握手，再读一条 Startup
        if startup.prelude.is_some() {
            client.write_all(b"N").await?;
            client.flush().await?;
            continue;
        }

        // CancelRequest 直接转发给主库，由上游按 pid/secret 处置
        let mut upstream =
            TcpStream::connect(format!("{}:{}", gw.deploy.host, gw.deploy.port)).await?;
        upstream.write_all(&startup.raw).await?;
        upstream.flush().await?;
        return pump(gw, client, upstream).await;
    }
}

/// 双向逐帧透传（`Pass` 分支）。改写要在 `intercept_client_frame` 返回 `Pass` 之外的分支实现。
pub async fn pump(gw: Arc<Gateway>, client: UnixStream, upstream: TcpStream) -> Result<(), Error> {
    let (mut cr, mut cw) = client.into_split();
    let (mut ur, mut uw) = upstream.into_split();

    loop {
        tokio::select! {
            from_client = read_frame(&mut cr) => {
                match from_client {
                    Ok(Some(f)) => match intercept_client_frame(&gw, &f) {
                        Intercept::Pass => {
                            if forward_frame(&mut uw, &f).await.is_err() { break; }
                        }
                        Intercept::Block { sqlstate, detail, hint } => {
                            let payload = crate::endpoint::frame::error_fields(
                                "ERROR", &sqlstate, &detail, &detail, &hint,
                            );
                            let _ = write_frame(&mut cw, b'E', &payload).await;
                            let _ = write_frame(&mut cw, b'Z', b"I").await;
                            break;
                        }
                    },
                    _ => break,
                }
            }
            from_upstream = read_frame(&mut ur) => {
                match from_upstream {
                    Ok(Some(f)) => {
                        if forward_frame(&mut cw, &f).await.is_err() { break; }
                    }
                    _ => break,
                }
            }
        }
    }
    Ok(())
}
