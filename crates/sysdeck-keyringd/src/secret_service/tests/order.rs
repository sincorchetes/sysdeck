//! The order in which the service comes to the bus, as the bus itself sees it.

use std::time::Duration;

use futures_util::StreamExt;
use zbus::{MessageStream, fdo::MonitoringProxy};

use super::*;

/// What the service asks of the bus, in order, as told by a connection that listens to all of it:
/// `watch` for the rule that says who left, `name` for the request of the name.
async fn asked_of_the_bus(label: &str) -> Vec<&'static str> {
    let folder = std::env::temp_dir().join(format!("sysdeck-ss-{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let state = State::in_folder(&folder).unwrap().with_params(LIGHT);
    let shared = Arc::new(Shared::new(state, None));
    let user = Arc::new(User {
        passwords: Mutex::default(),
        answers: Mutex::default(),
        asked: Mutex::default(),
    });
    let bus = PrivateBus::start();
    let listener = bus.connect().await;
    let monitoring = MonitoringProxy::new(&listener).await.unwrap();
    monitoring.become_monitor(&[], 0).await.unwrap();
    let mut heard = MessageStream::from(&listener);

    let server = bus.connect().await;
    let me = server.unique_name().unwrap().to_string();
    let programs = Arc::new(Programs::default());
    let (claim, _ctx) = serve_with_context(&server, shared, user, programs)
        .await
        .unwrap();
    assert_eq!(claim, Claim::Served);

    let mut asked = Vec::new();
    let all = async {
        while let Some(Ok(message)) = heard.next().await {
            let header = message.header();
            if header.sender().map(|sender| sender.as_str()) != Some(me.as_str()) {
                continue;
            }
            let body = message.body();
            match header.member().map(|member| member.as_str()) {
                Some("AddMatch") => {
                    let rule: &str = body.deserialize().unwrap_or_default();
                    if rule.contains("NameOwnerChanged") {
                        asked.push("watch");
                    }
                }
                Some("RequestName") => asked.push("name"),
                _ => {}
            }
            if asked.contains(&"watch") && asked.contains(&"name") {
                break;
            }
        }
    };
    let in_time = tokio::time::timeout(Duration::from_secs(30), all).await;
    let _ = fs::remove_dir_all(&folder);
    assert!(in_time.is_ok(), "the service asked only {asked:?}");
    asked
}

/// From the moment the name is the service's, a program can open a session and leave. If the
/// service began to listen for who leaves only afterwards, one that left in between would keep
/// its sessions for ever: nobody would say again that it is gone.
#[tokio::test(flavor = "multi_thread")]
async fn it_listens_for_who_leaves_before_anybody_can_reach_it() {
    assert_eq!(asked_of_the_bus("order").await, ["watch", "name"]);
}
