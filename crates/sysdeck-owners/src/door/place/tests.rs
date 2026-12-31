//! Where a door is made, in which folders it is not, how long an owner waits for it, and that the
//! service is asked to start. An owner that comes in is in `tests/door/`, in a process of its own.

use std::os::unix::fs::PermissionsExt;

use futures_util::StreamExt;
use sysdeck_testutil::{PrivateBus, TempDir};

use super::*;

const PLACE: Place = Place {
    folder: "sysdeck-thing",
};

#[test]
fn the_door_is_in_a_folder_of_its_own_in_the_runtime_folder() {
    assert_eq!(
        PLACE.path_in(Path::new("/run/user/1000")),
        PathBuf::from("/run/user/1000/sysdeck-thing/door.sock")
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

#[test]
fn the_folder_is_the_first_one_systemd_made_or_the_one_under_the_runtime_folder() {
    let runtime = Some(PathBuf::from("/run/user/1000"));
    let ours = Some(PathBuf::from("/run/user/1000/sysdeck-thing"));
    assert_eq!(
        PLACE.folder_of(
            Some("/run/user/1000/sysdeck-thing:/elsewhere".into()),
            runtime.clone()
        ),
        ours
    );
    assert_eq!(
        PLACE.folder_of(Some("relative".into()), runtime.clone()),
        ours,
        "a relative one is not one"
    );
    assert_eq!(PLACE.folder_of(None, runtime), ours);
    assert_eq!(PLACE.folder_of(None, None), None);
}

#[test]
fn the_door_is_made_in_a_folder_of_this_user_alone_and_said_where() {
    let runtime = TempDir::for_sockets("ow-place");
    let folder = runtime.path().join(PLACE.folder);
    let listener = open_in(&folder).unwrap();
    let mode = fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    assert_eq!(path_of(&listener), Some(folder.join(SOCKET)));
}

#[test]
fn a_door_left_by_a_service_that_is_gone_is_made_again() {
    let runtime = TempDir::for_sockets("ow-stale");
    let folder = runtime.path().join(PLACE.folder);
    drop(open_in(&folder).unwrap());
    assert!(folder.join(SOCKET).exists(), "left behind");
    let again = open_in(&folder).unwrap();
    assert_eq!(path_of(&again), Some(folder.join(SOCKET)));
}

#[test]
fn a_folder_that_others_may_enter_is_not_one_to_listen_in() {
    let runtime = TempDir::for_sockets("ow-open");
    let folder = runtime.path().join(PLACE.folder);
    fs::create_dir(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o750)).unwrap();
    let refused = open_in(&folder).unwrap_err();
    assert!(refused.to_string().contains("alone"), "{refused}");
    assert!(!folder.join(SOCKET).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_door_that_is_never_made_is_not_waited_for_past_the_wait() {
    let runtime = TempDir::new("ow-door-none");
    let began = Instant::now();
    let path = PLACE.path_in(runtime.path());
    let connection = reach_within(&path, Duration::from_millis(200), || {}).await;
    assert!(connection.is_err());
    assert!(began.elapsed() >= Duration::from_millis(200));
    assert!(began.elapsed() < Duration::from_secs(5));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bus_is_asked_to_start_the_service() {
    let bus = PrivateBus::start();
    let monitor = bus.connect().await;
    zbus::fdo::MonitoringProxy::new(&monitor)
        .await
        .unwrap()
        .become_monitor(&[], 0)
        .await
        .unwrap();
    let mut seen = zbus::MessageStream::from(&monitor);
    start(&bus.connect().await, "org.sysdeck.Thing1").await;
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
    assert_eq!(asked, Some(("org.sysdeck.Thing1".to_owned(), 0)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_door_that_is_there_is_knocked_at_without_waiting() {
    let runtime = TempDir::for_sockets("ow-door-there");
    let folder = runtime.path().join(PLACE.folder);
    // A door that nobody listens on any more: it is there, and refuses at once.
    drop(open_in(&folder).unwrap());
    let began = Instant::now();
    let connection = reach_within(&folder.join(SOCKET), Duration::from_secs(6), || {}).await;
    assert!(connection.is_err());
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "{:?}",
        began.elapsed()
    );
}
