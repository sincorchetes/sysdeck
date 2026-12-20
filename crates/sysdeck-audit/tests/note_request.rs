//! `note_request` on a private bus: the line that a service writes for a request that reaches it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use sysdeck_audit::{Journal, note_request};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, fdo, interface, message::Header};

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

struct Service(Lines);

#[interface(name = "org.sysdeck.AuditTest")]
impl Service {
    /// Notes a request about the process `pid` (`0` is about none) and how it went.
    async fn ask(
        &self,
        pid: u32,
        refuse: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) {
        let result = if refuse {
            Err(fdo::Error::AccessDenied("not authorized".into()))
        } else {
            Ok(())
        };
        note_request(&self.0, connection, &header, "do it", pid, &result).await;
    }
}

async fn asked(pid: u32, refuse: bool) -> String {
    let lines = Lines::default();
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name("org.sysdeck.AuditTest")
        .serve_at("/org/sysdeck/AuditTest", Service(lines.clone()))
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    client
        .call_method(
            Some("org.sysdeck.AuditTest"),
            "/org/sysdeck/AuditTest",
            Some("org.sysdeck.AuditTest"),
            "Ask",
            &(pid, refuse),
        )
        .await
        .unwrap();
    let said = lines.0.lock().unwrap().clone();
    assert_eq!(said.len(), 1, "one line for one request: {said:?}");
    said[0].clone()
}

fn uid() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_about_no_process_is_noted_with_who_asked_and_no_process() {
    assert_eq!(
        asked(0, false).await,
        format!("uid {} asked \"do it\": done", uid())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_about_a_process_names_it_and_a_refusal_says_why() {
    let me = std::process::id();
    let line = asked(me, false).await;
    let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
    assert_eq!(
        line,
        format!(
            "uid {} asked \"do it\" for pid {me} ({}): done",
            uid(),
            comm.trim()
        )
    );
    let refused = asked(0, true).await;
    assert!(
        refused.starts_with(&format!("uid {} asked \"do it\": refused: ", uid())),
        "{refused}"
    );
}
