//! Making a VPN out of a file, against the fake NetworkManager and real files.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use super::import::{expand, explain};
use super::*;
use crate::fake::{ADDED, Fake};
use sysdeck_core::vpn_import::ImportError;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A file with this name and content that goes away when the test is done.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str, content: impl AsRef<[u8]>) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-vpn-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        Self(path)
    }

    fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

fn conf() -> String {
    let key = |last: char| format!("{}{last}=", "B".repeat(42));
    format!(
        "[Interface]\nPrivateKey = {}\nAddress = 10.8.0.2/24\nTable = off\n\n[Peer]\nPublicKey = {}\nAllowedIPs = 0.0.0.0/0\nEndpoint = vpn.example.com:51820\n",
        key('A'),
        key('E')
    )
}

async fn import(fake: &Fake, path: &str) -> Result<Reply, String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&Command::Import {
            path: path.into(),
            keep: false,
        })
        .await
}

#[tokio::test]
async fn a_wireguard_file_becomes_a_saved_profile_and_says_what_was_left_out() {
    let fake = Fake::start().await;
    let file = Temp::new("office.conf", conf());
    let reply = import(&fake, &file.path()).await;
    let report = Report {
        profile: ADDED.into(),
        name: "office".into(),
        ignored: vec!["table".into()],
    };
    assert_eq!(reply, Ok(Reply::Imported(report)));
    assert_eq!(fake.log(), ["AddConnection wireguard office"]);
}

#[tokio::test]
async fn a_vpn_with_the_name_of_one_that_exists_is_not_made_twice() {
    let fake = Fake::start().await;
    let file = Temp::new("home.conf", conf());
    let error = import(&fake, &file.path()).await.unwrap_err();
    assert!(
        error.contains("home") && error.contains("already"),
        "{error}"
    );
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn what_is_not_a_good_file_is_refused_and_nothing_is_saved() {
    let fake = Fake::start().await;
    let big = Temp::new("big.conf", vec![b'#'; 70_000]);
    let binary = Temp::new("bin.conf", [0xff_u8, 0xfe, 0x00]);
    let plain = Temp::new("plain.conf", "just some words\n");
    let scripts = Temp::new(
        "scripts.conf",
        conf().replace("Table = off", "PostUp = rm -rf /"),
    );
    let directory = big.0.parent().unwrap().to_string_lossy().into_owned();
    for (path, part) in [
        (big.path(), "too large"),
        (binary.path(), "not a VPN file"),
        (plain.path(), "not a VPN file"),
        (scripts.path(), "PostUp"),
        (directory, "not a file"),
        ("/nonexistent/vpn.conf".to_owned(), "No such file"),
    ] {
        let error = import(&fake, &path).await.unwrap_err();
        assert!(error.contains(part), "{path}: {error}");
    }
    assert!(fake.log().is_empty());
}

#[test]
fn a_leading_tilde_is_the_home_directory_and_nothing_else_is_changed() {
    let home = std::ffi::OsStr::new("/home/me");
    assert_eq!(
        expand("~/vpn/work.conf", Some(home)),
        PathBuf::from("/home/me/vpn/work.conf")
    );
    assert_eq!(expand("~/x", None), PathBuf::from("~/x"));
    assert_eq!(
        expand("/etc/x.conf", Some(home)),
        PathBuf::from("/etc/x.conf")
    );
    assert_eq!(expand("a~/b", Some(home)), PathBuf::from("a~/b"));
}

#[test]
fn every_way_a_file_can_be_wrong_has_its_own_sentence() {
    for (error, part) in [
        (ImportError::TooLarge, "too large"),
        (ImportError::NotRecognized, "not a VPN file"),
        (ImportError::Missing("PrivateKey"), "no PrivateKey"),
        (ImportError::Bad(7, "key"), "Line 7"),
        (ImportError::Forbidden("PostUp"), "PostUp"),
        (ImportError::Unsupported("static key"), "static key"),
        (ImportError::TooMany("peers"), "too many peers"),
        (ImportError::Invalid, "can be saved"),
    ] {
        assert!(explain(&error).contains(part), "{error:?}");
    }
    assert!(explain(&ImportError::Bad(2, "port")).contains("port"));
    assert!(explain(&ImportError::Bad(2, "something new")).contains("something new"));
}

async fn create(fake: &Fake, name: &str, text: &str) -> Result<Reply, String> {
    let command = Command::CreateWireGuard {
        name: name.into(),
        config: Config(text.into()),
    };
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
}

#[tokio::test]
async fn what_was_filled_in_becomes_a_saved_wireguard_profile() {
    let fake = Fake::start().await;
    let reply = create(&fake, "office", &conf()).await;
    let report = Report {
        profile: ADDED.into(),
        name: "office".into(),
        ignored: vec!["table".into()],
    };
    assert_eq!(reply, Ok(Reply::Imported(report)));
    assert_eq!(fake.log(), ["AddConnection wireguard office"]);
}

#[tokio::test]
async fn what_was_filled_in_is_checked_again_and_a_name_in_use_is_refused() {
    let fake = Fake::start().await;
    let taken = create(&fake, "home", &conf()).await.unwrap_err();
    assert!(taken.contains("already"), "{taken}");
    let scripts = conf().replace("Table = off", "PostUp = rm -rf /");
    assert!(
        create(&fake, "office", &scripts)
            .await
            .unwrap_err()
            .contains("PostUp")
    );
    assert!(create(&fake, "office", "words").await.is_err());
    assert!(fake.log().is_empty());
}

const OPENVPN: &str = "remote vpn.example.com 1194\nca /ca.crt\nauth-user-pass\n";

#[tokio::test]
async fn an_openvpn_password_is_asked_each_time_unless_it_is_left_to_the_keyring() {
    for (keep, flags) in [(false, "2"), (true, "1")] {
        let fake = Fake::start().await;
        let file = Temp::new("office.ovpn", OPENVPN);
        let reply = NetworkManager::new(fake.bus.connect().await)
            .run(&Command::Import {
                path: file.path(),
                keep,
            })
            .await;
        assert!(reply.is_ok(), "{reply:?}");
        assert_eq!(
            fake.log(),
            [
                "AddConnection vpn office".to_owned(),
                format!("PasswordFlags {flags}")
            ],
            "keep {keep}"
        );
    }
}
