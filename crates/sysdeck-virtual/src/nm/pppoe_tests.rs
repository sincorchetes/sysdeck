//! Making PPPoE connections, against the fake NetworkManager.

use super::*;
use crate::{
    fake::{ADDED, ETH0, Fake},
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
