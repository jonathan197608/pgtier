//! `StartupMessage` 解析：只取「协议号 + 参数表」，认证与 `options` 原样透传。
//!
//! 三条要守住的语义（方案 §1.2）：
//! - 账号、库名、`options`、`application_name` **原样转发**，网关不改写；
//! - `SSLRequest` / `GSSENCRequest` 在 Unix socket 上不该出现，出现即按普通握手回 `N`；
//! - `CancelRequest` 直接转发到主库，由上游按 `pid/secret` 处置。

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt};

const PROTOCOL_3: i32 = 196_608; // 3.0
const CODE_SSL: i32 = 80_877_103;
const CODE_GSSENC: i32 = 80_877_104;
const CODE_CANCEL: i32 = 80_877_102;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    pub protocol: i32,
    pub params: Vec<(String, String)>,
    /// 原始字节（含 4 字节长度头），转发给上游用
    pub raw: Vec<u8>,
    /// `SSLRequest` / `GSSENCRequest`：握手前的一问一答
    pub prelude: Option<Prelude>,
    /// `CancelRequest`：`(pid, secret)`
    pub cancel: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prelude {
    Ssl,
    GssEnc,
}

impl Startup {
    pub fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn user(&self) -> Option<&str> {
        self.param("user")
    }

    pub fn database(&self) -> Option<&str> {
        self.param("database")
    }

    pub fn application_name(&self) -> Option<&str> {
        self.param("application_name")
    }

    /// 用于 `pgtier_meta.slot_map` 之外的路由标记：业务进程名（池的「谁」）。
    pub fn pool_hint(&self) -> Option<&str> {
        self.param("options")
    }
}

/// 读一条 Startup 形态的报文（无 tag 字节，长度头在最前）。
pub async fn read_startup<R>(r: &mut R) -> io::Result<Option<Startup>>
where
    R: AsyncRead + Unpin,
{
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = i32::from_be_bytes(len_buf);
    if !(8..=(1024 * 1024)).contains(&len) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("非法 startup 长度 {len}"),
        ));
    }
    let mut body = vec![0u8; (len - 4) as usize];
    r.read_exact(&mut body).await?;

    let code = i32::from_be_bytes([body[0], body[1], body[2], body[3]]);
    let mut raw = Vec::with_capacity(4 + body.len());
    raw.extend_from_slice(&len_buf);
    raw.extend_from_slice(&body);

    match code {
        CODE_SSL => Ok(Some(Startup {
            protocol: code,
            params: Vec::new(),
            raw,
            prelude: Some(Prelude::Ssl),
            cancel: None,
        })),
        CODE_GSSENC => Ok(Some(Startup {
            protocol: code,
            params: Vec::new(),
            raw,
            prelude: Some(Prelude::GssEnc),
            cancel: None,
        })),
        CODE_CANCEL => {
            if body.len() < 12 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "cancel 报文过短",
                ));
            }
            let pid = i32::from_be_bytes([body[4], body[5], body[6], body[7]]);
            let secret = i32::from_be_bytes([body[8], body[9], body[10], body[11]]);
            Ok(Some(Startup {
                protocol: code,
                params: Vec::new(),
                raw,
                prelude: None,
                cancel: Some((pid, secret)),
            }))
        }
        PROTOCOL_3 => {
            let mut params = Vec::new();
            let mut cur = String::new();
            let mut key: Option<String> = None;
            for b in &body[4..] {
                if *b == 0 {
                    if cur.is_empty() && key.is_none() {
                        break; // 结尾双零
                    }
                    match key.take() {
                        None => key = Some(cur.clone()),
                        Some(k) => params.push((k, cur.clone())),
                    }
                    cur.clear();
                } else {
                    cur.push(*b as char);
                }
            }
            Ok(Some(Startup {
                protocol: code,
                params,
                raw,
                prelude: None,
                cancel: None,
            }))
        }
        other => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("不支持的协议号 {other}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(params: &[(&str, &str)]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&PROTOCOL_3.to_be_bytes());
        for (k, v) in params {
            body.extend_from_slice(k.as_bytes());
            body.push(0);
            body.extend_from_slice(v.as_bytes());
            body.push(0);
        }
        body.push(0);
        let mut out = Vec::new();
        out.extend_from_slice(&((body.len() + 4) as i32).to_be_bytes());
        out.extend_from_slice(&body);
        out
    }

    #[tokio::test]
    async fn parses_params() {
        let raw = build(&[
            ("user", "app"),
            ("database", "app"),
            ("application_name", "gql"),
        ]);
        let mut cur = std::io::Cursor::new(raw);
        let s = read_startup(&mut cur).await.unwrap().unwrap();
        assert_eq!(s.user(), Some("app"));
        assert_eq!(s.database(), Some("app"));
        assert_eq!(s.application_name(), Some("gql"));
        assert!(s.prelude.is_none());
    }
}
