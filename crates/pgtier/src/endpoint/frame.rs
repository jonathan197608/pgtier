//! v3 帧读写：`tag: u8` + `len: i32`（含自身 4 字节）+ payload。

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// 单帧上限：护栏对齐 `MAX_STMT_BYTES` 的 4 倍，避免 Split 风暴。
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub tag: u8,
    pub payload: Vec<u8>,
}

/// 读一帧。返回 `Ok(None)` 表示对端优雅关闭。
pub async fn read_frame<R>(r: &mut R) -> io::Result<Option<Frame>>
where
    R: AsyncRead + Unpin,
{
    let mut tag = [0u8; 1];
    match r.read_exact(&mut tag).await {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf).await?;
    let len = i32::from_be_bytes(len_buf);
    if !(4..=(MAX_FRAME_BYTES as i32)).contains(&len) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("非法帧长度 {len}"),
        ));
    }
    let mut payload = vec![0u8; (len - 4) as usize];
    r.read_exact(&mut payload).await?;
    Ok(Some(Frame {
        tag: tag[0],
        payload,
    }))
}

/// 写一帧（长度含自身 4 字节，与 v3 一致）。
pub async fn write_frame<W>(w: &mut W, tag: u8, payload: &[u8]) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    let len = (payload.len() + 4) as i32;
    w.write_all(&[tag]).await?;
    w.write_all(&len.to_be_bytes()).await?;
    w.write_all(payload).await?;
    w.flush().await
}

/// 直接转发一个已读到的帧。
pub async fn forward_frame<W>(w: &mut W, f: &Frame) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    write_frame(w, f.tag, &f.payload).await
}

/// 帧的辅助构造：`ErrorResponse` 字段区（`S` severity / `C` code / `M` message / `D` detail / `H` hint）。
pub fn error_fields(
    severity: &str,
    code: &str,
    message: &str,
    detail: &str,
    hint: &str,
) -> Vec<u8> {
    let mut v = Vec::new();
    for (k, val) in [
        (b'S', severity),
        (b'C', code),
        (b'M', message),
        (b'D', detail),
        (b'H', hint),
    ] {
        if val.is_empty() {
            continue;
        }
        v.push(k);
        v.extend_from_slice(val.as_bytes());
        v.push(0);
    }
    v.push(0);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn frame_roundtrip() {
        let mut buf = Vec::new();
        write_frame(&mut buf, b'Q', b"select 1\0").await.unwrap();
        let mut cur = std::io::Cursor::new(buf);
        let f = read_frame(&mut cur).await.unwrap().unwrap();
        assert_eq!(f.tag, b'Q');
        assert_eq!(f.payload, b"select 1\0");
    }

    #[test]
    fn error_fields_are_null_terminated() {
        let f = error_fields("ERROR", "0A000", "msg", "detail", "permanent");
        assert_eq!(*f.last().unwrap(), 0);
        assert_eq!(f.iter().filter(|b| **b == 0).count(), 6);
    }
}
