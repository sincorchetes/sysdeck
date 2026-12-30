//! Where the door is, how long an owner waits for it, and that the service is asked to start. An
//! owner that comes in is in `tests/keyring_door.rs`, in a process of its own.

use std::time::Instant;

use futures_util::StreamExt;
use sysdeck_testutil::{PrivateBus, TempDir};

use super::*;

#[test]
fn the_door_is_in_a_folder_of_its_own_in_the_runtime_folder() {
    assert_eq!(
        path_in(Path::new("/run/user/1000")),
        PathBuf::from("/run/user/1000/sysdeck-keyring/door.sock")
    );
}

#[test]
fn only_an_absolute_runtime_folder_is_one() {
    assert_eq!(runtime_from(None), None);
    assert_eq!(runtime_from(Some("run/user/1000".into())), None);
    assert_eq!(
        runtime_from(Some("/run/user/1000".into())),
        Some(PathBuf::from("/run/user/1000"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_door_that_is_never_made_is_not_waited_for_past_the_wait() {
    let runtime = TempDir::new("core-door-none");
    let began = Instant::now();
    let connection = reach(&path_in(runtime.path()), Duration::from_millis(200), || {}).await;
    assert!(connection.is_err());
    assert!(began.elapsed() >= Duration::from_millis(200));
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bus_is_asked_to_start_the_keyring() {
    let bus = PrivateBus::start();
    let monitor = bus.connect().await;
    zbus::fdo::MonitoringProxy::new(&monitor)
        .await
        .unwrap()
        .become_monitor(&[], 0)
        .await
        .unwrap();
    let mut seen = zbus::MessageStream::from(&monitor);
    start(&bus.connect().await).await;
    let asked = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(Ok(message)) = seen.next().await {
            let header = message.header();
            if header
                .member()
                .is_some_and(|member| member == "StartServiceByName")
            {
                return message.body().deserialize::<(String, u32)>().ok();
            }
        }
        None
    })
    .await
    .ok()
    .flatten();
    assert_eq!(asked, Some((NAME.to_owned(), 0)));
}
