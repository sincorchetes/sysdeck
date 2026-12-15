//! What the indicator does, against a NetworkManager on a private bus.

use super::*;
use crate::{
    fake::{Fake, PROFILE, WLAN},
    indicator::{Link, Radio},
};

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

async fn pin_of(nm: &NetworkManager, ssid: &str) -> Pin {
    let view = read_on(nm).await.unwrap();
    view.networks
        .into_iter()
        .find(|n| n.ssid == ssid)
        .unwrap()
        .pin
}

#[tokio::test]
async fn the_menu_reads_the_networks_and_the_icon_does_not() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let view = read_on(&nm).await.unwrap();
    let names: Vec<_> = view.networks.iter().map(|n| n.ssid.as_str()).collect();
    assert_eq!(names, ["home", "cafe"]);
    let status = status_on(&nm).await.unwrap();
    assert_eq!((status.radio, status.link), (view.radio, view.link));
    assert_eq!((status.radio, status.link), (Radio::On, Link::Connected));
}

#[tokio::test]
async fn without_networkmanager_there_is_nothing_to_read() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(read_on(&nm).await, None);
    assert_eq!(status_on(&nm).await, None);
    assert_eq!(interface_path_on(&nm).await, None);
    assert!(!scan_on(&nm).await);
    assert!(!disconnect_on(&nm).await);
}

#[tokio::test]
async fn the_path_of_the_interface_is_the_one_of_the_wifi_device() {
    let fake = Fake::start().await;
    let path = interface_path_on(&client(&fake).await).await;
    assert_eq!(path.as_deref(), Some(WLAN));
}

#[tokio::test]
async fn a_scan_is_asked_of_the_interface_and_says_whether_it_was_taken() {
    let fake = Fake::start().await;
    assert!(scan_on(&client(&fake).await).await);
    assert_eq!(fake.log(), ["RequestScan 0"]);
    let refusing = Fake::refusing_scans("no").await;
    assert!(!scan_on(&client(&refusing).await).await);
}

#[tokio::test]
async fn the_interface_is_left() {
    let fake = Fake::start().await;
    assert!(disconnect_on(&client(&fake).await).await);
    assert_eq!(fake.log(), ["Disconnect"]);
}

#[tokio::test]
async fn the_radio_command_is_carried_out() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    assert!(run_on(&nm, &Command::Radio { on: false }).await);
    assert_eq!(status_on(&nm).await.unwrap().radio, Radio::Off);
    assert_eq!(fake.log(), ["Radio false"]);
}

#[tokio::test]
async fn a_saved_network_is_joined_through_its_profile() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let pin = pin_of(&nm, "home").await;
    assert_eq!(connect_on(&nm, &pin).await, Joined::Done);
    assert_eq!(fake.log(), [format!("Activate {PROFILE} {WLAN} /")]);
}

#[tokio::test]
async fn a_secured_network_with_no_profile_asks_for_its_password_and_sends_nothing() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let pin = pin_of(&nm, "cafe").await;
    assert_eq!(connect_on(&nm, &pin).await, Joined::NeedsSecret);
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_joining_that_networkmanager_refuses_has_failed() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let pin = pin_of(&nm, "home").await;
    drop(fake);
    assert_eq!(connect_on(&nm, &pin).await, Joined::Failed);
}

#[tokio::test(start_paused = true)]
async fn a_burst_of_changes_is_told_once_and_a_later_one_again() {
    let (tell, mut told) = mpsc::channel(8);
    let (send, changes) = mpsc::unbounded_channel::<()>();
    let task = tokio::spawn(async move { settle(stream_of(changes), &tell).await });
    for _ in 0..5 {
        send.send(()).unwrap();
    }
    tokio::time::sleep(SETTLE * 2).await;
    assert!(told.try_recv().is_ok(), "the burst was told");
    assert!(told.try_recv().is_err(), "and told once");
    send.send(()).unwrap();
    tokio::time::sleep(SETTLE * 2).await;
    assert!(told.try_recv().is_ok(), "a later change is told again");
    drop(send);
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_change_is_not_told_before_it_has_settled() {
    let (tell, mut told) = mpsc::channel(8);
    let (send, changes) = mpsc::unbounded_channel::<()>();
    let task = tokio::spawn(async move { settle(stream_of(changes), &tell).await });
    send.send(()).unwrap();
    tokio::time::sleep(SETTLE / 2).await;
    assert!(told.try_recv().is_err());
    drop(send);
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn nothing_is_told_once_nobody_listens() {
    let (tell, told) = mpsc::channel(8);
    drop(told);
    let (send, changes) = mpsc::unbounded_channel::<()>();
    send.send(()).unwrap();
    // Returns at once: with the receiver gone there is nothing to wait for.
    settle(stream_of(changes), &tell).await;
}

#[tokio::test]
async fn what_the_radio_does_is_followed_and_told() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let (tell, mut told) = mpsc::channel(1);
    let following = tokio::spawn({
        let nm = nm.clone();
        async move { follow_on(&nm, &tell).await }
    });
    // Until the rule is on the bus a change would be missed: wait for the first telling.
    let outsider = client(&fake).await;
    for _ in 0..50 {
        outsider.run(&Command::Radio { on: false }).await.unwrap();
        outsider.run(&Command::Radio { on: true }).await.unwrap();
        let told = tokio::time::timeout(Duration::from_millis(200), told.recv()).await;
        if matches!(told, Ok(Some(()))) {
            following.abort();
            return;
        }
    }
    panic!("a change of the radio was never told");
}

fn stream_of(
    mut receiver: mpsc::UnboundedReceiver<()>,
) -> std::pin::Pin<Box<dyn Stream<Item = ()> + Send>> {
    Box::pin(futures_util::stream::poll_fn(move |cx| {
        receiver.poll_recv(cx)
    }))
}
