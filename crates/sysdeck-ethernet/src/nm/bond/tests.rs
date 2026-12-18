use super::*;
use crate::fake::{ETH0, ETH1, Fake};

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

fn create(name: &str, mode: &str, members: Vec<Member>) -> Command {
    Command::CreateBond {
        name: name.into(),
        mode: mode.into(),
        members,
    }
}

#[tokio::test]
async fn a_bond_is_made_with_its_profile_its_members_and_brought_up() {
    let fake = Fake::start().await;
    let members = vec![member("eth0", ETH0), member("eth1", ETH1)];
    let reply = run(&fake, create("bond1", "802.3ad", members)).await;
    assert_eq!(reply, Ok(Reply::Done));
    let added = "/org/freedesktop/NetworkManager/Settings/9";
    assert_eq!(
        fake.log(),
        [
            "AddConnection bond bond1 -".to_owned(),
            "AddConnection 802-3-ethernet bond1 slave eth0 bond1".to_owned(),
            "AddConnection 802-3-ethernet bond1 slave eth1 bond1".to_owned(),
            format!("Activate {added} / /"),
            format!("Activate {added} {ETH0} /"),
            format!("Activate {added} {ETH1} /"),
        ]
    );
}

#[tokio::test]
async fn what_is_not_acceptable_is_refused_and_nothing_is_made() {
    let fake = Fake::start().await;
    let one = || vec![member("eth0", ETH0)];
    for command in [
        create("bad name", "802.3ad", one()),
        create("bond1", "round-robin", one()),
        create("bond1", "802.3ad", vec![]),
        create("bond1", "802.3ad", vec![member("eth0", "/org/bluez/hci0")]),
        create("bond1", "802.3ad", vec![member("e th0", ETH0)]),
        create("bond1", "802.3ad", vec![member("eth0", ETH0); 9]),
    ] {
        assert!(run(&fake, command).await.is_err());
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_bond_and_the_profiles_of_its_members_are_deleted() {
    let fake = Fake::start().await;
    let reply = run(
        &fake,
        Command::DeleteBond {
            name: "bond0".into(),
        },
    )
    .await;
    assert_eq!(reply, Ok(Reply::Done));
    assert_eq!(
        fake.log(),
        [
            "Delete bond0".to_owned(),
            "Delete bond0 slave eth1".to_owned()
        ]
    );
}

#[tokio::test]
async fn a_path_handed_out_again_after_the_listing_deletes_nothing_and_says_so() {
    let fake = Fake::start().await;
    fake.reuse_the_paths();
    let delete = Command::DeleteBond {
        name: "bond0".into(),
    };
    let error = run(&fake, delete).await.unwrap_err();
    assert_eq!(error, rust_i18n::t!("profile_changed"));
    assert!(fake.log().iter().all(|line| !line.starts_with("Delete")));
}

#[tokio::test]
async fn a_bond_that_does_not_exist_or_has_a_bad_name_is_not_deleted() {
    let fake = Fake::start().await;
    let missing = run(
        &fake,
        Command::DeleteBond {
            name: "bond7".into(),
        },
    )
    .await;
    assert!(missing.unwrap_err().contains("bond7"));
    let bad = run(
        &fake,
        Command::DeleteBond {
            name: "../x".into(),
        },
    )
    .await;
    assert!(bad.is_err());
    assert!(fake.log().is_empty());
}

#[test]
fn the_profile_of_a_bond_has_its_mode_and_takes_addresses_from_the_network() {
    let profile = master_profile("bond1", "802.3ad");
    let connection = &profile["connection"];
    let kind: &str = (&connection["type"]).try_into().unwrap();
    assert_eq!(kind, "bond");
    let options: HashMap<String, String> = connection_options(&profile);
    assert_eq!(options["mode"], "802.3ad");
    assert!(profile.contains_key("ipv4") && profile.contains_key("ipv6"));
}

fn connection_options(profile: &NewProfile) -> HashMap<String, String> {
    HashMap::<String, String>::try_from(profile["bond"]["options"].try_clone().unwrap()).unwrap()
}

#[test]
fn the_profile_of_a_member_names_its_bond_and_its_interface() {
    let profile = member_profile("bond1", "eth0");
    let connection = &profile["connection"];
    let text = |key: &str| -> String {
        let value: &str = (&connection[key]).try_into().unwrap();
        value.to_owned()
    };
    assert_eq!(text("master"), "bond1");
    assert_eq!(text("slave-type"), "bond");
    assert_eq!(text("interface-name"), "eth0");
    assert_eq!(text("id"), "bond1 slave eth0");
}
