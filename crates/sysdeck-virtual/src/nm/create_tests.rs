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

#[tokio::test]
async fn a_bridge_gets_its_own_profile_and_one_for_each_member_and_all_are_brought_up() {
    let fake = Fake::start().await;
    let command = bridge("br1", vec![member("eth0", ETH0), member("eth1", ETH1)]);
    assert_eq!(run(&fake, command).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        [
            "AddConnection bridge br1 master=- parent=-".to_owned(),
            "AddConnection 802-3-ethernet br1 slave eth0 master=br1 parent=-".to_owned(),
            "AddConnection 802-3-ethernet br1 slave eth1 master=br1 parent=-".to_owned(),
            format!("Activate {ADDED} / /"),
            format!("Activate {ADDED} {ETH0} /"),
            format!("Activate {ADDED} {ETH1} /"),
        ]
    );
}

#[tokio::test]
async fn a_step_that_fails_takes_away_what_was_already_made() {
    let fake = Fake::start().await;
    let command = bridge("br1", vec![member("eth0", ETH0), member("boom", ETH1)]);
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
        ["Delete br0".to_owned(), "Delete slave".to_owned()]
    );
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

fn pppoe(name: &str, user: &str, password: Option<&str>, service: &str) -> Command {
    Command::CreatePppoe {
        name: name.into(),
        parent: member("eth0", ETH0),
        user: user.into(),
        password: password.map(crate::model::Secret::new),
        service: service.into(),
    }
}

#[tokio::test]
async fn a_pppoe_connection_is_saved_with_its_user_and_password_and_brought_up_on_its_interface() {
    let fake = Fake::start().await;
    let command = pppoe("Orange", "ana@isp", Some("hunter2"), "fibra");
    assert_eq!(run(&fake, command).await, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        [
            "AddConnection pppoe Orange parent=eth0 user=ana@isp password=hunter2 service=fibra"
                .to_owned(),
            format!("Activate {ADDED} {ETH0} /"),
        ]
    );
}

#[tokio::test]
async fn without_a_password_or_service_neither_is_sent() {
    let fake = Fake::start().await;
    run(&fake, pppoe("Orange", "ana", None, "")).await.unwrap();
    assert_eq!(
        fake.log()[0],
        "AddConnection pppoe Orange parent=eth0 user=ana password=- service=-"
    );
}

#[tokio::test]
async fn a_pppoe_that_does_not_pass_the_checks_sends_nothing() {
    let fake = Fake::start().await;
    let outside = Command::CreatePppoe {
        name: "Orange".into(),
        parent: member("eth0", "/org/bluez/hci0"),
        user: "ana".into(),
        password: None,
        service: String::new(),
    };
    let commands = [
        pppoe("", "ana", None, ""),
        pppoe("Orange", "", None, ""),
        pppoe("Orange", "a\nb", None, ""),
        pppoe("Orange", "ana", Some("x\u{7}"), ""),
        outside,
    ];
    for command in commands {
        assert!(run(&fake, command).await.is_err());
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_pppoe_that_fails_to_save_leaves_nothing_behind() {
    let fake = Fake::start().await;
    assert!(run(&fake, pppoe("boom", "ana", None, "")).await.is_err());
    assert!(
        fake.log().is_empty(),
        "nothing was saved, so nothing is deleted"
    );
}

#[tokio::test]
async fn deleting_a_pppoe_takes_only_its_profile() {
    let fake = Fake::start().await;
    let delete = Command::Delete {
        name: "Movistar".into(),
        kind: Kind::Pppoe,
    };
    assert_eq!(run(&fake, delete).await, Ok(Reply::Done));
    assert_eq!(fake.log(), ["Delete Movistar"]);
}

#[tokio::test]
async fn the_password_of_a_pppoe_never_shows_in_the_debug_of_its_command() {
    let shown = format!("{:?}", pppoe("Orange", "ana", Some("hunter2"), ""));
    assert!(!shown.contains("hunter2"), "{shown}");
}
