//! Adding a VPN of a plugin, against the fake NetworkManager and real directories.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use sysdeck_core::vpn_plugins::Plugin;

use super::create::plugins_in;
use super::*;
use crate::fake::{ADDED, Fake};

static NEXT: AtomicU32 = AtomicU32::new(0);
const OPENVPN: &str = "org.freedesktop.NetworkManager.openvpn";

/// A directory that goes away when the test is done.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-vpn-plugins-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn put(&self, file: &str, content: impl AsRef<[u8]>) {
        std::fs::write(self.0.join(file), content).unwrap();
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn name_file(name: &str) -> String {
    format!("[VPN Connection]\nname={name}\nservice=org.freedesktop.NetworkManager.{name}\n")
}

fn openvpn() -> Plugin {
    Plugin {
        name: "openvpn".into(),
        service: OPENVPN.into(),
    }
}

async fn nm(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn the_plugins_are_the_valid_name_files_of_every_directory_once() {
    let (first, second) = (Temp::new(), Temp::new());
    first.put("nm-openvpn-service.name", name_file("openvpn"));
    first.put("nm-l2tp-service.name", name_file("l2tp"));
    first.put("readme.txt", name_file("txt"));
    first.put("junk.name", "not a name file");
    first.put("big.name", vec![b'#'; 9000]);
    first.put("binary.name", [0xff_u8, 0xfe]);
    second.put("nm-openvpn-service.name", name_file("openvpn"));
    let missing = PathBuf::from("/nonexistent/vpn");
    let found = plugins_in(&[first.0.clone(), missing, second.0.clone()]).await;
    let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["l2tp", "openvpn"]);
}

#[tokio::test]
async fn a_new_vpn_of_an_installed_plugin_is_saved_and_reported() {
    let fake = Fake::start().await;
    let reply = nm(&fake)
        .await
        .create_among(&[openvpn()], OPENVPN, " office ")
        .await;
    let report = Report {
        profile: ADDED.into(),
        name: "office".into(),
        ignored: vec![],
    };
    assert_eq!(reply, Ok(report));
    assert_eq!(fake.log(), ["AddConnection vpn office"]);
}

#[tokio::test]
async fn nothing_is_saved_for_a_plugin_that_is_not_there_a_taken_or_a_bad_name() {
    let fake = Fake::start().await;
    let nm = nm(&fake).await;
    let among = |service: &'static str, name: &'static str| {
        let nm = nm.clone();
        async move {
            nm.create_among(&[openvpn()], service, name)
                .await
                .unwrap_err()
        }
    };
    assert!(
        among("org.freedesktop.NetworkManager.l2tp", "a")
            .await
            .contains("plugin")
    );
    let taken = among(OPENVPN, "home").await;
    assert!(
        taken.contains("home") && taken.contains("already"),
        "{taken}"
    );
    assert!(among(OPENVPN, "  ").await.contains("name"));
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_new_vpn_starts_from_a_saved_one_of_the_same_plugin_or_from_what_is_certain() {
    let fake = Fake::start().await;
    let nm = nm(&fake).await;
    let saved = nm.snapshot().await.unwrap().vpns;
    let learned = nm.starting_options(&openvpn(), &saved).await;
    assert!(
        learned
            .iter()
            .any(|(key, value)| key == "remote" && value == "vpn.example.org"),
        "{learned:?}"
    );
    let certain = nm.starting_options(&openvpn(), &[]).await;
    assert_eq!(certain, [("connection-type".to_owned(), "tls".to_owned())]);
}
