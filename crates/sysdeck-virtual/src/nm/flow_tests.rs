//! Reading the state against the fake NetworkManager.

use super::*;
use crate::{
    fake::{BR0, ETH0, ETH1, Fake, MEMBER_PROFILE, PPP0, PPPOE_PROFILE},
    model::{Base, LinkState},
};

async fn snapshot(fake: &Fake) -> Snapshot {
    NetworkManager::new(fake.bus.connect().await)
        .snapshot()
        .await
        .unwrap()
}

fn link<'a>(snapshot: &'a Snapshot, name: &str) -> &'a Link {
    snapshot.links.iter().find(|l| l.name == name).expect(name)
}

#[tokio::test]
async fn only_virtual_interfaces_are_listed_the_connected_ones_first() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let names: Vec<_> = snapshot.links.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        ["br0", "Movistar", "br9", "eth0.10", "gre1", "vx10"],
        "wired and WiFi are left out"
    );
}

#[tokio::test]
async fn a_bridge_says_what_it_is_made_of_and_its_address() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let bridge = link(&snapshot, "br0");
    assert_eq!(
        (bridge.kind, bridge.state),
        (Kind::Bridge, LinkState::Connected)
    );
    assert_eq!(bridge.members, ["eth1"]);
    assert_eq!(bridge.addresses, ["192.168.5.2/24"]);
    assert_eq!(bridge.gateway.as_deref(), Some("192.168.5.1"));
    assert_eq!(bridge.mac, "AA:BB:CC:DD:EE:99");
    assert!(bridge.profile.is_some());
}

#[tokio::test]
async fn a_vlan_says_what_it_is_on_and_its_id() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let vlan = link(&snapshot, "eth0.10");
    assert_eq!(
        (vlan.kind, vlan.state),
        (Kind::Vlan, LinkState::Disconnected)
    );
    assert_eq!(
        (vlan.parent.as_deref(), vlan.vlan_id),
        (Some("eth0"), Some(10))
    );
    assert!(vlan.profile.is_some());
}

#[tokio::test]
async fn a_bridge_that_is_saved_but_not_active_is_listed_from_its_profile() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let saved = link(&snapshot, "br9");
    assert_eq!(
        (saved.path.as_str(), saved.state),
        ("", LinkState::Disconnected)
    );
    assert_eq!(
        saved.members,
        ["eth5"],
        "the interfaces its profiles put in it"
    );
    assert!(saved.profile.is_some());
}

#[tokio::test]
async fn what_a_bridge_or_vlan_can_be_made_of_is_read_and_what_is_taken_is_marked() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let find = |name: &str| snapshot.candidates.iter().find(|c| c.member.name == name);
    let eth0 = find("eth0").unwrap();
    assert_eq!(
        (eth0.base, eth0.taken, eth0.member.path.as_str()),
        (Base::Wired, false, ETH0)
    );
    let eth1 = find("eth1").unwrap();
    assert_eq!(
        (eth1.taken, eth1.member.path.as_str()),
        (true, ETH1),
        "it is in br0"
    );
    let br0 = find("br0").unwrap();
    assert_eq!(
        (br0.base, br0.taken, br0.member.path.as_str()),
        (Base::Bridge, false, BR0)
    );
    assert!(find("wlan0").is_none() && find("eth0.10").is_none());
}

#[tokio::test]
async fn the_profile_that_makes_eth1_a_member_is_not_taken_for_a_bridge() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    assert!(
        snapshot
            .links
            .iter()
            .all(|l| l.profile.as_deref() != Some(MEMBER_PROFILE))
    );
}

#[tokio::test]
async fn without_networkmanager_it_says_so() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let nm = NetworkManager::new(bus.connect().await);
    assert_eq!(nm.snapshot().await, Err(Failure::Unavailable));
}

#[tokio::test]
async fn a_pppoe_connection_that_is_up_is_listed_by_the_name_of_its_profile_once() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let pppoe: Vec<_> = snapshot
        .links
        .iter()
        .filter(|l| l.kind == Kind::Pppoe)
        .collect();
    assert_eq!(
        pppoe.len(),
        1,
        "the profile is not listed again for having no device"
    );
    let link = pppoe[0];
    assert_eq!(
        (link.name.as_str(), link.state),
        ("Movistar", LinkState::Connected)
    );
    assert_eq!(
        (link.parent.as_deref(), link.user.as_str()),
        (Some("eth0"), "ana@isp")
    );
    assert_eq!(link.profile.as_deref(), Some(PPPOE_PROFILE));
    assert_eq!(link.path, PPP0, "it is the device ppp0 that is taken down");
    assert_eq!(link.addresses, ["192.168.5.2/24"]);
}

#[tokio::test]
async fn a_gre_tunnel_says_its_two_ends_and_a_vxlan_its_id_and_group() {
    let fake = Fake::start().await;
    let snapshot = snapshot(&fake).await;
    let gre = link(&snapshot, "gre1");
    assert_eq!((gre.kind, gre.state), (Kind::Gre, LinkState::Disconnected));
    assert_eq!(
        (gre.local.as_str(), gre.remote.as_str()),
        ("10.0.0.1", "10.0.0.2")
    );
    assert!(
        gre.profile.is_some(),
        "its profile is matched by name, not listed twice"
    );
    let vxlan = link(&snapshot, "vx10");
    assert_eq!(vxlan.kind, Kind::Vxlan);
    assert_eq!(
        (vxlan.vlan_id, vxlan.remote.as_str()),
        (Some(10), "239.1.1.1")
    );
    assert_eq!(
        (vxlan.local.as_str(), vxlan.parent.as_deref()),
        ("10.0.0.1", Some("eth0"))
    );
    assert_eq!(
        snapshot.links.iter().filter(|l| l.name == "gre1").count(),
        1
    );
}
