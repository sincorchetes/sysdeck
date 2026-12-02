//! Reading and saving the options of a VPN plugin, against the fake NetworkManager.

use sysdeck_core::vpn_options::Options;

use super::*;
use crate::fake::{Fake, HOME, WORK};

fn pairs(list: &[(&str, &str)]) -> Options {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn save(profile: &str, options: Options, reapply: bool) -> Command {
    Command::SaveOptions {
        profile: profile.into(),
        options,
        reapply,
    }
}

async fn run(fake: &Fake, command: Command) -> Result<Reply, String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
}

async fn options_of(fake: &Fake, profile: &str) -> Result<Reply, String> {
    let profile = profile.into();
    run(fake, Command::LoadOptions { profile }).await
}

#[tokio::test]
async fn the_options_come_with_the_user_first_and_then_by_name() {
    let fake = Fake::start().await;
    let expected = pairs(&[
        ("user-name", "ana"),
        ("ca", "/etc/ca.pem"),
        ("remote", "vpn.example.org"),
    ]);
    assert_eq!(options_of(&fake, WORK).await, Ok(Reply::Options(expected)));
}

#[tokio::test]
async fn a_vpn_that_is_not_a_plugin_has_no_options() {
    let fake = Fake::start().await;
    let error = options_of(&fake, HOME).await.unwrap_err();
    assert!(error.contains("no plugin options"), "{error}");
}

#[tokio::test]
async fn saved_options_replace_the_old_ones_and_the_secrets_are_sent_again() {
    let fake = Fake::start().await;
    let new = pairs(&[
        ("user-name", "bob"),
        ("remote", "vpn.example.net"),
        ("port", "443"),
    ]);
    assert_eq!(
        run(&fake, save(WORK, new.clone(), false)).await,
        Ok(Reply::Done)
    );
    let log = fake.log();
    assert_eq!(log.len(), 1, "nothing is connected again: {log:?}");
    assert!(
        log[0].starts_with("Update work secrets=password="),
        "{log:?}"
    );
    let mut expected = new;
    expected[1..].sort();
    assert_eq!(options_of(&fake, WORK).await, Ok(Reply::Options(expected)));
}

#[tokio::test]
async fn an_empty_user_name_is_taken_out_of_the_profile() {
    let fake = Fake::start().await;
    let new = pairs(&[("user-name", ""), ("remote", "x")]);
    run(&fake, save(WORK, new, false)).await.unwrap();
    let expected = pairs(&[("remote", "x")]);
    assert_eq!(options_of(&fake, WORK).await, Ok(Reply::Options(expected)));
}

#[tokio::test]
async fn a_vpn_that_is_up_is_connected_again_after_saving() {
    let fake = Fake::start().await;
    run(&fake, save(WORK, pairs(&[("remote", "x")]), true))
        .await
        .unwrap();
    assert!(fake.log().contains(&format!("Activate {WORK} / /")));
}

#[tokio::test]
async fn options_that_do_not_pass_the_checks_are_not_saved_and_nothing_is_activated() {
    let fake = Fake::start().await;
    for bad in [
        pairs(&[("bad key", "x")]),
        pairs(&[("key", "bad\u{1b}")]),
        pairs(&[("a", "1"), ("a", "2")]),
    ] {
        assert!(run(&fake, save(WORK, bad, true)).await.is_err());
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_profile_outside_the_saved_ones_is_never_called() {
    let fake = Fake::start().await;
    assert!(options_of(&fake, "/org/bluez/hci0").await.is_err());
    let save = save("/org/bluez/hci0", pairs(&[("a", "1")]), true);
    assert!(run(&fake, save).await.is_err());
    assert!(fake.log().is_empty());
}
