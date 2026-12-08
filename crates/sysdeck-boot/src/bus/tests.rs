//! The client against a fake logind on a private bus.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;

type Log = Arc<Mutex<Vec<String>>>;

struct Logind {
    log: Log,
    entry: String,
}

#[interface(name = "org.freedesktop.login1.Manager")]
impl Logind {
    #[zbus(property)]
    fn boot_loader_entries(&self) -> Vec<String> {
        vec!["a.conf".into(), "bad\u{1b}".into(), "b.conf".into()]
    }

    #[zbus(property)]
    fn reboot_to_boot_loader_entry(&self) -> String {
        self.entry.clone()
    }

    #[zbus(property)]
    fn reboot_to_firmware_setup(&self) -> bool {
        false
    }

    fn can_reboot_to_boot_loader_entry(&self) -> String {
        "challenge".into()
    }

    fn can_reboot_to_firmware_setup(&self) -> String {
        "na".into()
    }

    fn set_reboot_to_boot_loader_entry(&mut self, entry: String) {
        self.log.lock().unwrap().push(format!("entry {entry}"));
        self.entry = entry;
    }

    fn set_reboot_to_firmware_setup(&self, on: bool) {
        self.log.lock().unwrap().push(format!("setup {on}"));
    }
}

async fn serve() -> (PrivateBus, Connection, Connection, Log) {
    let bus = PrivateBus::start();
    let log = Log::default();
    let logind = Logind {
        log: log.clone(),
        entry: String::new(),
    };
    let server = bus
        .builder()
        .name(SERVICE)
        .serve_at(PATH, logind)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    (bus, server, client, log)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_entries_and_what_can_be_chosen_are_read() {
    let (_bus, _server, client, _log) = serve().await;
    let got = next(&client).await.unwrap();
    assert_eq!(got.entries, ["a.conf", "b.conf"]);
    assert_eq!(got.entry, None);
    assert!(got.can_entry && !got.can_setup && !got.firmware_setup);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_choice_is_asked_and_taken_back() {
    let (_bus, _server, client, log) = serve().await;
    choose(&client, &Choice::Entry("b.conf".into()))
        .await
        .unwrap();
    choose(&client, &Choice::FirmwareSetup).await.unwrap();
    choose(&client, &Choice::Nothing).await.unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        ["entry b.conf", "setup true", "entry "]
    );
    assert!(choose(&client, &Choice::Entry("x\n".into())).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_logind_it_fails() {
    let bus = PrivateBus::start();
    assert!(next(&bus.connect().await).await.is_err());
}

/// Run by hand to check the real logind answers as the fake does: it only reads.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "talks to the logind of this machine"]
async fn the_real_logind_is_understood() {
    let conn = Connection::system().await.unwrap();
    let got = next(&conn).await.unwrap();
    println!("{got:#?}");
}
