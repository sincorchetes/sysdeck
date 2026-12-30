//! Making and deleting bridges and VLANs, against the fake NetworkManager.

use super::*;
use crate::{
    fake::{ADDED, ETH0, ETH1, Fake, SAVED_PROFILE},
    model::Member,
};

fn member(name: &str, path: &str) -> Member {
    Member {
        name: name.into(),
        path: path.into(),
    }
}

async fn run(fake: &Fake, command: Command) -> Result<Reply, String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
}

fn bridge(name: &str, members: Vec<Member>) -> Command {
    Command::CreateBridge {
        name: name.into(),
        stp: true,
        members,
    }
}

/// An interface that no bridge or bond holds, beside `eth0`.
const FREE: &str = "/org/freedesktop/NetworkManager/Devices/9";

#[tokio::test]
async fn a_bridge_gets_its_own_profile_and_one_for_each_member_and_all_are_brought_up() {
    let fake = Fake::start().await;
    let command = bridge("br1", vec![member("eth0", ETH0), member("eth2", FREE)]);
    assert_eq!(run(&fake, command).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        [
            "AddConnection bridge br1 master=- parent=-".to_owned(),
            "AddConnection 802-3-ethernet br1 slave eth0 master=br1 parent=-".to_owned(),
            "AddConnection 802-3-ethernet br1 slave eth2 master=br1 parent=-".to_owned(),
            format!("Activate {ADDED} / /"),
            format!("Activate {ADDED} {ETH0} /"),
            format!("Activate {ADDED} {FREE} /"),
        ]
    );
}

#[tokio::test]
async fn a_member_that_a_bridge_holds_now_is_refused_before_anything_is_made() {
    let fake = Fake::start().await;
    // `eth1` is in `br0`.
    let command = bridge("br1", vec![member("eth0", ETH0), member("eth1", ETH1)]);
    let refused = run(&fake, command).await.unwrap_err();
    assert!(refused.contains("eth1"), "{refused}");
    assert!(fake.log().is_empty(), "nothing was made");
}

#[tokio::test]
async fn a_step_that_fails_takes_away_what_was_already_made() {
    let fake = Fake::start().await;
    let command = bridge("br1", vec![member("eth0", ETH0), member("boom", FREE)]);
    assert!(run(&fake, command).await.is_err());
    assert_eq!(
        fake.log(),
        [
            "AddConnection bridge br1 master=- parent=-".to_owned(),
            "AddConnection 802-3-ethernet br1 slave eth0 master=br1 parent=-".to_owned(),
            "Delete added".to_owned(),
            "Delete added".to_owned(),
        ],
        "both made profiles are deleted, and nothing was brought up"
    );
}

#[tokio::test]
async fn a_vlan_is_made_on_its_interface_and_brought_up() {
    let fake = Fake::start().await;
    let command = Command::CreateVlan {
        name: "vlan20".into(),
        parent: member("eth0", ETH0),
        id: 20,
    };
    assert_eq!(run(&fake, command).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        [
            "AddConnection vlan vlan20 master=- parent=eth0".to_owned(),
            format!("Activate {ADDED} / /"),
        ]
    );
}

#[tokio::test]
async fn what_does_not_pass_the_checks_sends_nothing() {
    let fake = Fake::start().await;
    let vlan = |name: &str, id: u32| Command::CreateVlan {
        name: name.into(),
        parent: member("eth0", ETH0),
        id,
    };
    let commands = [
        bridge("bad name", vec![member("eth0", ETH0)]),
        bridge("br1", vec![]),
        bridge("br1", vec![member("bad name", ETH0)]),
        bridge("br1", vec![member("eth0", "/org/bluez/hci0")]),
        vlan("", 10),
        vlan("vlan20", 0),
        vlan("vlan20", 4095),
        Command::CreateVlan {
            name: "vlan20".into(),
            parent: member("eth0", "/org/bluez/hci0"),
            id: 20,
        },
        Command::Delete {
            name: "bad name".into(),
            kind: Kind::Bridge,
        },
    ];
    for command in commands {
        assert!(run(&fake, command).await.is_err());
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn deleting_a_bridge_takes_it_away_first_and_then_the_profiles_of_its_members() {
    let fake = Fake::start().await;
    let delete = Command::Delete {
        name: "br0".into(),
        kind: Kind::Bridge,
    };
    assert_eq!(run(&fake, delete).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        ["Delete br0".to_owned(), "Delete slave of br0".to_owned()]
    );
}

#[tokio::test]
async fn a_path_handed_out_again_after_the_listing_deletes_nothing_and_says_so() {
    let fake = Fake::start().await;
    fake.reuse_the_paths();
    let delete = Command::Delete {
        name: "br0".into(),
        kind: Kind::Bridge,
    };
    let error = run(&fake, delete).await.unwrap_err();
    assert_eq!(error, rust_i18n::t!("profile_changed"));
    assert!(fake.log().iter().all(|line| !line.starts_with("Delete")));
}

#[tokio::test]
async fn deleting_a_saved_bridge_that_is_not_active_works_too() {
    let fake = Fake::start().await;
    let delete = Command::Delete {
        name: "br9".into(),
        kind: Kind::Bridge,
    };
    assert_eq!(run(&fake, delete).await, Ok(Reply::Done));
    assert_eq!(fake.log().len(), 2);
    assert!(fake.log().contains(&"Delete slave of br9".to_owned()));
}

#[tokio::test]
async fn deleting_a_vlan_takes_only_its_profile() {
    let fake = Fake::start().await;
    let delete = Command::Delete {
        name: "eth0.10".into(),
        kind: Kind::Vlan,
    };
    assert_eq!(run(&fake, delete).await, Ok(Reply::Done));
    assert_eq!(fake.log(), ["Delete eth0.10"]);
}

#[tokio::test]
async fn deleting_what_has_no_profile_says_so_and_deletes_nothing() {
    let fake = Fake::start().await;
    let delete = Command::Delete {
        name: "br7".into(),
        kind: Kind::Bridge,
    };
    let error = run(&fake, delete).await.unwrap_err();
    assert!(error.contains("br7"), "{error}");
    let wrong_kind = Command::Delete {
        name: "br0".into(),
        kind: Kind::Vlan,
    };
    assert!(run(&fake, wrong_kind).await.is_err());
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn connecting_uses_the_profile_on_the_device_or_lets_networkmanager_make_it() {
    let fake = Fake::start().await;
    let connect = |interface: &str| Command::Connect {
        interface: interface.into(),
        profile: SAVED_PROFILE.into(),
    };
    run(&fake, connect(ETH0)).await.unwrap();
    run(&fake, connect("")).await.unwrap();
    assert_eq!(
        fake.log(),
        [
            format!("Activate {SAVED_PROFILE} {ETH0} /"),
            format!("Activate {SAVED_PROFILE} / /")
        ]
    );
}

#[tokio::test]
async fn disconnecting_takes_the_device_down_and_a_path_outside_networkmanager_is_never_called() {
    let fake = Fake::start().await;
    run(
        &fake,
        Command::Disconnect {
            interface: ETH0.into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(fake.log(), ["Disconnect eth0"]);
    let outside = "/org/bluez/hci0";
    assert!(
        run(
            &fake,
            Command::Disconnect {
                interface: outside.into()
            }
        )
        .await
        .is_err()
    );
    let connect = Command::Connect {
        interface: outside.into(),
        profile: SAVED_PROFILE.into(),
    };
    assert!(run(&fake, connect).await.is_err());
    assert_eq!(fake.log().len(), 1);
}
