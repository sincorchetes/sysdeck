//! End-to-end tests over a real `UnixListener` speaking the Docker / Podman Engine HTTP/1.1 API:
//! container & image listing, lifecycle POSTs, multiplexed log streaming, and anti-TOCTOU aborts.

use std::{
    fs,
    sync::{Arc, Mutex},
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixListener,
};

use super::*;
use crate::{
    model::{EngineEndpoint, EngineKind},
    safety::TargetPin,
};

const CNT_ID: &str = "0123456789abcdef0123456789abcdef";
const IMG_ID: &str = "fedcba9876543210fedcba9876543210";

fn respond(code: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}

#[tokio::test]
async fn unix_socket_client_reads_acts_streams_logs_and_blocks_toctou_delete() {
    let dir = std::env::temp_dir().join(format!("sysdeck-cnt-bus-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("podman.sock");
    let listener = UnixListener::bind(&sock).unwrap();

    let state = Arc::new(Mutex::new("exited".to_owned()));
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let st_srv = state.clone();
    let calls_srv = calls.clone();

    let server = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = [0_u8; 1024];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            if n == 0 {
                continue;
            }
            let first = String::from_utf8_lossy(&buf[..n])
                .lines()
                .next()
                .unwrap_or("")
                .to_owned();
            let parts: Vec<&str> = first.split_ascii_whitespace().collect();
            let (method, path) = (*parts.first().unwrap_or(&""), *parts.get(1).unwrap_or(&""));
            let reply = match (method, path) {
                ("GET", "/v1.41/info") => respond(
                    "200 OK",
                    "application/json",
                    br#"{"ServerVersion":"5.3.1","SecurityOptions":["name=rootless","name=selinux"]}"#,
                ),
                ("GET", "/v1.41/containers/json?all=1") => {
                    let s = st_srv.lock().unwrap().clone();
                    let body = format!(
                        r#"[{{"Id":"{CNT_ID}","Names":["/redis"],"Image":"redis:7","Command":"redis-server","State":"{s}","Status":"Up","Ports":[{{"IP":"127.0.0.1","PrivatePort":6379,"PublicPort":6379,"Type":"tcp"}}],"Mounts":[{{"Type":"bind","Source":"/srv/redis","Destination":"/data","Mode":"Z","RW":true}},{{"Type":"bind","Source":"/srv/raw","Destination":"/raw","Mode":"","RW":false}}]}}]"#
                    );
                    respond("200 OK", "application/json", body.as_bytes())
                }
                ("GET", "/v1.41/images/json") => {
                    let body = format!(
                        r#"[{{"Id":"sha256:{IMG_ID}","RepoTags":["alpine:3.20"],"Size":7800000,"Containers":0}}]"#
                    );
                    respond("200 OK", "application/json", body.as_bytes())
                }
                ("GET", p) if p.ends_with("/logs?stdout=1&stderr=1&tail=200") => {
                    let line = b"\x1b[33mReady to accept connections\x1b[0m\n";
                    let mut framed = vec![1, 0, 0, 0];
                    framed.extend_from_slice(&(line.len() as u32).to_be_bytes());
                    framed.extend_from_slice(line);
                    respond("200 OK", "application/octet-stream", &framed)
                }
                (m, p) => {
                    calls_srv.lock().unwrap().push(format!("{m} {p}"));
                    respond("204 No Content", "application/json", b"")
                }
            };
            let _ = stream.write_all(&reply).await;
        }
    });

    let client = SocketClient::with_candidates(vec![EngineEndpoint {
        kind: EngineKind::Podman,
        socket: sock.clone(),
        rootless_path: true,
    }]);

    let snap = client.read().await.unwrap();
    assert_eq!(snap.info.version, "5.3.1");
    assert!(snap.info.is_rootless() && snap.info.selinux);
    assert_eq!(snap.containers[0].name, "redis");
    assert_eq!(snap.containers[0].ports, ["127.0.0.1:6379->6379/tcp"]);
    assert_eq!(
        snap.containers[0].mounts,
        ["/srv/redis:/data:rw,Z", "/srv/raw:/raw:ro"]
    );
    assert_eq!(snap.containers[0].unlabeled_binds, 1);
    assert_eq!(snap.images[0].primary_tag(), "alpine:3.20");

    let logs = client.logs(CNT_ID.into(), "redis".into()).await.unwrap();
    assert_eq!(logs, ["Ready to accept connections"]);

    client.act(Action::Start(CNT_ID.into())).await.unwrap();

    // TOCTOU: container transitions to "running" externally right before RemoveContainer -> abort!
    *state.lock().unwrap() = "running".into();
    let pin = TargetPin {
        id: CNT_ID.into(),
        short_id: "0123456789ab".into(),
        label: "redis".into(),
    };
    assert!(
        client
            .act(Action::RemoveContainer(pin.clone()))
            .await
            .is_err()
    );

    // Once stopped again, RemoveContainer succeeds.
    *state.lock().unwrap() = "exited".into();
    client.act(Action::RemoveContainer(pin)).await.unwrap();

    server.abort();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        *calls.lock().unwrap(),
        [
            format!("POST /v1.41/containers/{CNT_ID}/start"),
            format!("DELETE /v1.41/containers/{CNT_ID}"),
        ]
    );
}

#[tokio::test]
async fn missing_sockets_report_no_socket() {
    let client = SocketClient::with_candidates(vec![]);
    assert_eq!(client.read().await, Err(Trouble::NoSocket));
}
