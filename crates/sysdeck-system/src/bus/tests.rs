use sysdeck_testutil::PrivateBus;

use super::*;
use crate::fake::{Fake, Machine};

fn system(fake: &Fake, connection: Connection) -> System {
    let _ = fake;
    System::reading(connection, "/nonexistent/NIXOS".into())
}

#[tokio::test(flavor = "multi_thread")]
async fn everything_is_read_and_what_is_not_the_languages_is_dropped() {
    let fake = Fake::start(Machine::default()).await;
    let snapshot = system(&fake, fake.client().await).snapshot().await.unwrap();
    let host = snapshot.host.unwrap();
    assert_eq!(host.hostname, "tank-live");
    assert_eq!(host.static_name, "tank");
    assert_eq!(host.os, "NixOS 26.05");
    assert_eq!(host.kernel, "6.18.63");
    let time = snapshot.time.unwrap();
    assert_eq!(time.zone, "Europe/Madrid");
    assert!(time.ntp && time.can_ntp && time.synchronized && !time.local_rtc);
    let locale = snapshot.locale.unwrap();
    assert_eq!(locale.lang, "en_US.UTF-8");
    assert_eq!(
        locale.variables,
        ["LANG=en_US.UTF-8", "LC_TIME=es_ES.UTF-8"]
    );
    assert_eq!(locale.keymap, "us");
    assert_eq!(snapshot.zones.len(), 4);
    assert!(!snapshot.declarative);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_is_declarative_says_so() {
    let fake = Fake::start(Machine::default()).await;
    let marker = std::env::temp_dir().join(format!("sysdeck-system-nixos-{}", std::process::id()));
    std::fs::write(&marker, "").unwrap();
    let snapshot = System::reading(fake.client().await, marker.clone())
        .snapshot()
        .await
        .unwrap();
    assert!(snapshot.declarative);
    let _ = std::fs::remove_file(marker);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_systemd_services_there_is_nothing_to_show_and_it_says_why() {
    let bus = PrivateBus::start();
    let error = System::reading(bus.connect().await, "/x".into())
        .snapshot()
        .await
        .unwrap_err();
    assert!(!error.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_is_saved_and_then_given_to_the_kernel_from_a_key_press() {
    let fake = Fake::start(Machine::default()).await;
    let system = system(&fake, fake.client().await);
    system
        .run(&Command::SetHostname("desk".into()))
        .await
        .unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["SetStaticHostname desk true", "SetHostname desk true"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_wrong_is_refused_before_anything_is_sent() {
    let fake = Fake::start(Machine::default()).await;
    let system = system(&fake, fake.client().await);
    for bad in [
        Command::SetHostname("bad name".into()),
        Command::SetPretty("a\u{1b}b".into()),
        Command::SetZone("../../etc".into()),
        Command::SetLanguage("en-US".into()),
        Command::SetKeymap("-x".into()),
    ] {
        assert!(system.run(&bad).await.is_err(), "{bad:?}");
    }
    assert!(fake.calls.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_zone_the_switch_and_the_keymap_are_asked_as_they_are() {
    let fake = Fake::start(Machine::default()).await;
    let system = system(&fake, fake.client().await);
    system.run(&Command::SetZone("UTC".into())).await.unwrap();
    system.run(&Command::SetNtp(false)).await.unwrap();
    system
        .run(&Command::SetPretty("My PC".into()))
        .await
        .unwrap();
    system.run(&Command::SetKeymap("es".into())).await.unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            "SetTimezone UTC true",
            "SetNTP false true",
            "SetPrettyHostname My PC true",
            // The console only: the graphical keyboard is not converted.
            "SetVConsoleKeyboard es [] false true",
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn changing_the_language_keeps_the_other_variables() {
    let fake = Fake::start(Machine::default()).await;
    let system = system(&fake, fake.client().await);
    system
        .run(&Command::SetLanguage("es_ES.UTF-8".into()))
        .await
        .unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["SetLocale LC_TIME=es_ES.UTF-8,LANG=es_ES.UTF-8 true"],
        "the one that is not the language's is not sent back"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_the_system_is_told_in_its_own_words() {
    let fake = Fake::start(Machine {
        refuses: true,
        ..Machine::default()
    })
    .await;
    let reason = system(&fake, fake.client().await)
        .run(&Command::SetZone("UTC".into()))
        .await
        .unwrap_err();
    assert_eq!(reason, "Read-only file system");
}

#[test]
fn only_a_refresh_is_not_followed_by_a_reading_of_its_own() {
    assert!(!Command::Refresh.rereads());
    assert!(Command::SetNtp(true).rereads());
}
