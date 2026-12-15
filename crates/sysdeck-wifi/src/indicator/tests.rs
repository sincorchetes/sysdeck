use super::*;
use crate::model::Interface;

fn network(ssid: &str, security: Security, saved: Option<&str>, strength: u8) -> Network {
    Network {
        path: format!("/org/freedesktop/NetworkManager/AccessPoint/{ssid}"),
        ssid: ssid.to_owned(),
        strength,
        security,
        frequency_mhz: 2412,
        active: false,
        saved: saved.map(str::to_owned),
    }
}

fn snapshot(networks: Vec<Network>) -> Snapshot {
    Snapshot {
        enabled: true,
        hardware_enabled: true,
        interface: Some(Interface {
            path: "/org/freedesktop/NetworkManager/Devices/2".into(),
            name: "wlan0".into(),
            state: LinkState::Disconnected,
        }),
        networks,
        ..Snapshot::default()
    }
}

fn pin_of(snapshot: &Snapshot, ssid: &str) -> Pin {
    let found = snapshot.networks.iter().find(|n| n.ssid == ssid).unwrap();
    net_of(found).pin
}

#[test]
fn a_machine_with_no_wifi_interface_has_no_view() {
    let mut none = snapshot(vec![]);
    none.interface = None;
    assert_eq!(view_of(&none), None);
}

#[test]
fn the_radio_and_the_link_are_told_apart() {
    let mut now = snapshot(vec![]);
    let radio = |s: &Snapshot| view_of(s).unwrap().radio;
    assert_eq!(radio(&now), Radio::On);
    now.enabled = false;
    assert_eq!(radio(&now), Radio::Off);
    now.hardware_enabled = false;
    assert_eq!(radio(&now), Radio::Blocked, "a switch of the machine wins");
    for (state, link) in [
        (LinkState::Unavailable, Link::Disconnected),
        (LinkState::Disconnected, Link::Disconnected),
        (LinkState::Connecting, Link::Connecting),
        (LinkState::Connected, Link::Connected),
    ] {
        now.interface.as_mut().unwrap().state = state;
        assert_eq!(view_of(&now).unwrap().link, link);
    }
}

#[test]
fn the_view_lists_at_most_a_dozen_networks_in_the_order_they_came() {
    let many = (0..40)
        .map(|n| network(&format!("net{n}"), Security::Wpa2, None, 90 - n))
        .collect();
    let view = view_of(&snapshot(many)).unwrap();
    assert_eq!(view.networks.len(), MOST_NETWORKS);
    assert_eq!(view.networks[0].ssid, "net0");
}

#[test]
fn a_network_says_whether_it_is_secured_and_whether_it_is_saved() {
    let now = snapshot(vec![
        network("cafe", Security::Open, None, 40),
        network("home", Security::Wpa2, Some("/profile/1"), 80),
    ]);
    let view = view_of(&now).unwrap();
    assert_eq!(
        (view.networks[0].secured, view.networks[0].saved),
        (false, false)
    );
    assert_eq!(
        (view.networks[1].secured, view.networks[1].saved),
        (true, true)
    );
}

#[test]
fn a_saved_network_is_joined_with_its_profile_and_an_open_one_with_no_password() {
    let now = snapshot(vec![
        network("home", Security::Wpa2, Some("/profile/1"), 80),
        network("cafe", Security::Open, None, 40),
    ]);
    assert!(matches!(
        plan(&now, &pin_of(&now, "home")),
        Ok(Command::Connect { profile, .. }) if profile == "/profile/1"
    ));
    assert!(matches!(
        plan(&now, &pin_of(&now, "cafe")),
        Ok(Command::Join {
            password: None,
            security: Security::Open,
            ..
        })
    ));
}

#[test]
fn a_secured_network_with_no_profile_needs_the_window() {
    let now = snapshot(vec![network("new", Security::Wpa3, None, 70)]);
    assert!(matches!(
        plan(&now, &pin_of(&now, "new")),
        Err(Joined::NeedsSecret)
    ));
}

#[test]
fn a_network_that_is_gone_or_changed_since_it_was_shown_is_never_joined() {
    let before = snapshot(vec![network("home", Security::Wpa2, Some("/p/1"), 80)]);
    let pin = pin_of(&before, "home");
    let gone = snapshot(vec![network("other", Security::Wpa2, None, 80)]);
    assert!(matches!(plan(&gone, &pin), Err(Joined::Changed)));
    // The same name, now open: a twin that downgraded.
    let open = snapshot(vec![network("home", Security::Open, None, 99)]);
    assert!(matches!(plan(&open, &pin), Err(Joined::Changed)));
    // The same name and security, but not the profile the user saw.
    let other = snapshot(vec![network("home", Security::Wpa2, Some("/p/2"), 80)]);
    assert!(matches!(plan(&other, &pin), Err(Joined::Changed)));
    let mut no_interface = before.clone();
    no_interface.interface = None;
    assert!(matches!(plan(&no_interface, &pin), Err(Joined::Changed)));
}

#[test]
fn the_status_is_what_the_view_says_without_the_networks() {
    let mut now = snapshot(vec![network("home", Security::Wpa2, None, 80)]);
    now.interface.as_mut().unwrap().state = LinkState::Connected;
    let view = view_of(&now).unwrap();
    assert_eq!(
        status_of(&now),
        Some(Status {
            radio: view.radio,
            link: view.link
        })
    );
    assert_eq!(view.networks.len(), 1);
    now.interface = None;
    assert_eq!(status_of(&now), None);
}

#[tokio::test(start_paused = true)]
async fn a_burst_of_changes_is_told_once_and_a_later_one_again() {
    let (tell, mut told) = mpsc::channel(8);
    let (send, changes) = mpsc::unbounded_channel::<()>();
    let changes = tokio_stream_of(changes);
    let task = tokio::spawn(async move { settle(changes, &tell).await });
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
    let task = tokio::spawn(async move { settle(tokio_stream_of(changes), &tell).await });
    send.send(()).unwrap();
    tokio::time::sleep(SETTLE / 2).await;
    assert!(told.try_recv().is_err());
    drop(send);
    task.await.unwrap();
}

fn tokio_stream_of(
    mut rx: mpsc::UnboundedReceiver<()>,
) -> std::pin::Pin<Box<dyn Stream<Item = ()> + Send>> {
    Box::pin(futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx)))
}
