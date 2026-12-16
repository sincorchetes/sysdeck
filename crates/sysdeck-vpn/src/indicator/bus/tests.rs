//! What the indicator does, against a NetworkManager on a private bus.

use std::time::Duration;

use super::*;
use crate::{
    fake::{Fake, HOME},
    nm::Command,
};

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

async fn pin_of(nm: &NetworkManager, name: &str) -> Pin {
    let view = read_on(nm).await.unwrap();
    view.vpns.into_iter().find(|e| e.name == name).unwrap().pin
}

#[tokio::test]
async fn the_menu_reads_the_vpns_and_the_icon_only_whether_one_is_up() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let names: Vec<_> = read_on(&nm)
        .await
        .unwrap()
        .vpns
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["work", "home"]);
    assert_eq!(status_on(&nm).await, Some(Status { up: true }));
}

#[tokio::test]
async fn without_networkmanager_there_is_nothing_to_read() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(read_on(&nm).await, None);
    assert_eq!(status_on(&nm).await, None);
    let pin = Pin {
        profile: HOME.into(),
        name: "home".into(),
        up: false,
    };
    assert_eq!(toggle_on(&nm, &pin).await, Toggled::Failed);
}

#[tokio::test]
async fn a_vpn_that_is_up_is_taken_down_and_one_that_is_down_is_brought_up() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let work = pin_of(&nm, "work").await;
    assert_eq!(toggle_on(&nm, &work).await, Toggled::Done);
    assert_eq!(status_on(&nm).await, Some(Status { up: false }));
    let home = pin_of(&nm, "home").await;
    assert_eq!(toggle_on(&nm, &home).await, Toggled::Done);
    assert_eq!(status_on(&nm).await, Some(Status { up: true }));
    assert_eq!(fake.log().len(), 2);
}

#[tokio::test]
async fn a_vpn_that_changed_since_it_was_shown_is_left_alone() {
    let fake = Fake::start().await;
    let nm = client(&fake).await;
    let home = pin_of(&nm, "home").await;
    nm.run(&Command::Connect {
        profile: HOME.into(),
    })
    .await
    .unwrap();
    let before = fake.log();
    assert_eq!(toggle_on(&nm, &home).await, Toggled::Changed);
    assert_eq!(fake.log(), before);
}

#[tokio::test]
async fn a_vpn_coming_up_is_followed_and_told() {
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
        let home = Command::Connect {
            profile: HOME.into(),
        };
        outsider.run(&home).await.unwrap();
        let told = tokio::time::timeout(Duration::from_millis(200), told.recv()).await;
        if matches!(told, Ok(Some(()))) {
            following.abort();
            return;
        }
    }
    panic!("a VPN coming up was never told");
}
