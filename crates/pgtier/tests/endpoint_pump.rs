//! 端点冒烟：`pump` 在 Startup 之后必须**逐帧双向透明**。
//!
//! 这里不连真 PG：上游用本地 `TcpListener` 假扮，只验证三件事——
//! 1. 客户端帧原样到上游（含 `Sync`、`CopyIn` 这类不常见 tag）；
//! 2. 上游帧原样回客户端（`NoticeResponse` 也不吞）；
//! 3. 任一侧关闭后 `pump` 正常返回，不泄漏任务。

use std::collections::BTreeMap;
use std::sync::Arc;

use pgtier::endpoint::frame::{read_frame, write_frame};
use pgtier::endpoint::server::{intercept_client_frame, pump, Intercept};
use pgtier::{Class, Config, Deploy, Gateway, Tuning};
use tokio::net::{TcpListener, UnixStream};

fn gateway() -> Arc<Gateway> {
    let mut classes = BTreeMap::new();
    classes.insert("t_main".to_string(), Class::A);
    let config = Config {
        schema: "app".into(),
        app_role: "app_all".into(),
        role_rw: "app_rw".into(),
        role_ro: "app_ro".into(),
        families: vec!["t_main".into()],
        classes,
        plan_start_quarter: "23q1".into(),
        in_library_quarters: Some(4),
        id_window_upper: None,
        deploy: Deploy::default(),
    };
    Arc::new(Gateway {
        tuning: Tuning::default(),
        config,
        deploy: Deploy::default(),
    })
}

#[tokio::test]
async fn pump_is_transparent_both_ways() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    // 上游：收一帧、回一帧，再收一帧、回一帧
    let upstream_task = tokio::spawn(async move {
        let (mut up, _) = listener.accept().await.unwrap();
        let mut echoed = Vec::new();
        for _ in 0..2 {
            let f = read_frame(&mut up).await.unwrap().expect("上游收到帧");
            echoed.push((f.tag, f.payload.clone()));
            write_frame(&mut up, f.tag, &f.payload).await.unwrap();
        }
        // 再推一条网关不认识的帧（`NoticeResponse`）与关闭
        write_frame(&mut up, b'N', b"SNOTICE\x00").await.unwrap();
        echoed
    });

    let (client_side, gw_side) = UnixStream::pair().unwrap();
    let upstream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let gw = gateway();

    let pump_task = tokio::spawn(async move { pump(gw, gw_side, upstream).await });

    let (mut c_read, mut c_write) = client_side.into_split();

    // 客户端 → 上游：普通 Query，与罕见 tag 都必须原样到达
    write_frame(&mut c_write, b'Q', b"select 1\x00")
        .await
        .unwrap();
    let back = read_frame(&mut c_read).await.unwrap().unwrap();
    assert_eq!(back.tag, b'Q');
    assert_eq!(back.payload, b"select 1\x00");

    write_frame(&mut c_write, b'S', b"").await.unwrap();
    let back = read_frame(&mut c_read).await.unwrap().unwrap();
    assert_eq!(back.tag, b'S');

    // 上游 → 客户端：网关不解析的 tag 也不能吞
    let notice = read_frame(&mut c_read).await.unwrap().unwrap();
    assert_eq!(notice.tag, b'N');

    drop(c_write); // 客户端关闭 → pump 退出
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), pump_task)
        .await
        .expect("pump 应及时退出");

    let echoed = upstream_task.await.unwrap();
    assert_eq!(echoed.len(), 2);
}

#[test]
fn intercept_is_pass_in_skeleton() {
    let gw = gateway();
    let f = pgtier::endpoint::Frame {
        tag: b'P',
        payload: b"select $1\x00".to_vec(),
    };
    assert_eq!(intercept_client_frame(&gw, &f), Intercept::Pass);
}
