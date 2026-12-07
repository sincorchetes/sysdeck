//! Integration tests for `org.freedesktop.fwupd`: reading devices/upgrades/remotes, passing sealed
//! `memfd` file descriptors over D-Bus to `UpdateMetadata` and `Install`, and anti-TOCTOU aborts.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;
use zbus::{
    OwnedFd, OwnedVariant, Variant, fdo, interface,
    message::{Flags, Header},
};

use super::{
    bus::{PATH, SERVICE},
    parse::Dict,
    *,
};
use crate::{
    fetch::sealed_memfd,
    model::{FLAG_INTERNAL, FLAG_REQUIRE_AC, FLAG_UPDATABLE, REMOTE_KIND_DOWNLOAD},
};

type Calls = Arc<Mutex<Vec<(String, bool)>>>;

fn interactive(header: &Header<'_>) -> bool {
    header
        .primary()
        .flags()
        .contains(Flags::ALLOW_INTERACTIVE_AUTH)
}

fn kv<T: Into<Variant<'static>>>(k: &str, v: T) -> (String, OwnedVariant) {
    (k.into(), OwnedVariant::try_from(v.into()).unwrap())
}

struct FakePayloads;

impl PayloadSource for FakePayloads {
    fn metadata_pair(&self, _meta: &str, _sig: &str) -> Result<(File, File), String> {
        Ok((sealed_memfd(b"<lvfs/>")?, sealed_memfd(b"JCAT")?))
    }
    fn remote_cab(&self, _url: &str) -> Result<File, String> {
        sealed_memfd(b"MSCF-REMOTE")
    }
    fn local_cab(&self, _path: &str) -> Result<File, String> {
        sealed_memfd(b"MSCF-LOCAL")
    }
}

struct FakeFwupd {
    version: Arc<Mutex<String>>,
    battery_level: Arc<Mutex<u32>>,
    calls: Calls,
}

#[interface(name = "org.freedesktop.fwupd")]
impl FakeFwupd {
    #[zbus(property)]
    fn daemon_version(&self) -> String {
        "2.1.10".into()
    }
    #[zbus(property)]
    fn only_trusted(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn battery_level(&self) -> u32 {
        *self.battery_level.lock().unwrap()
    }
    #[zbus(property)]
    fn battery_threshold(&self) -> u32 {
        25
    }
    fn get_devices(&self) -> Vec<Dict> {
        vec![Dict::from([
            kv("DeviceId", "0123456789abcdef"),
            kv("Name", "System Firmware"),
            kv("Vendor", "Framework"),
            kv("Version", self.version.lock().unwrap().clone()),
            kv("Flags", FLAG_INTERNAL | FLAG_UPDATABLE | FLAG_REQUIRE_AC),
        ])]
    }
    fn get_upgrades(&self, _id: String) -> fdo::Result<Vec<Dict>> {
        Ok(vec![Dict::from([
            kv("Version", "03.06"),
            kv("Summary", "Capsule update"),
            kv("RemoteId", "lvfs"),
            kv(
                "Locations",
                vec!["https://cdn.fwupd.org/downloads/fw.cab".to_owned()],
            ),
            kv("TrustFlags", 1_u64),
        ])])
    }
    fn get_remotes(&self) -> Vec<Dict> {
        vec![Dict::from([
            kv("RemoteId", "lvfs"),
            kv("Title", "LVFS"),
            kv("Kind", REMOTE_KIND_DOWNLOAD),
            kv("Enabled", true),
            kv(
                "MetadataUri",
                "https://cdn.fwupd.org/downloads/firmware.xml.zst",
            ),
        ])]
    }
    fn update_metadata(
        &self,
        remote_id: String,
        data: OwnedFd,
        sig: OwnedFd,
        #[zbus(header)] header: Header<'_>,
    ) {
        let mut d = String::new();
        File::from(std::os::fd::OwnedFd::from(data))
            .read_to_string(&mut d)
            .unwrap();
        let mut s = String::new();
        File::from(std::os::fd::OwnedFd::from(sig))
            .read_to_string(&mut s)
            .unwrap();
        self.calls
            .lock()
            .unwrap()
            .push((format!("meta {remote_id} {d} {s}"), interactive(&header)));
    }
    fn install(
        &self,
        id: String,
        handle: OwnedFd,
        _opts: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
    ) {
        let mut cab = String::new();
        File::from(std::os::fd::OwnedFd::from(handle))
            .read_to_string(&mut cab)
            .unwrap();
        self.calls
            .lock()
            .unwrap()
            .push((format!("install {id} {cab}"), interactive(&header)));
    }
}

fn desktop_sysfs() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-fw-sys-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("class/power_supply")).unwrap();
    dir
}

#[tokio::test]
async fn passes_sealed_memfds_over_dbus_and_aborts_on_battery_or_version_toctou() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let version = Arc::new(Mutex::new("03.05".to_owned()));
    let bat = Arc::new(Mutex::new(80_u32));
    let _svc = bus
        .builder()
        .name(SERVICE)
        .serve_at(
            PATH,
            FakeFwupd {
                version: version.clone(),
                battery_level: bat.clone(),
                calls: calls.clone(),
            },
        )
        .build()
        .await
        .unwrap();
    let sysfs = desktop_sysfs();
    let client = Bus::over(bus.connect().await, sysfs.clone(), Arc::new(FakePayloads));

    let snap = client.read().await.unwrap();
    assert_eq!(snap.daemon.version, "2.1.10");
    assert_eq!(snap.devices[0].upgrades[0].version, "03.06");

    client.act(Action::RefreshMetadata).await.unwrap();
    let pin = DevicePin {
        device_id: "0123456789abcdef".into(),
        current_version: "03.05".into(),
    };
    client
        .act(Action::Upgrade {
            pin: pin.clone(),
            download_uri: "https://cdn.fwupd.org/downloads/fw.cab".into(),
        })
        .await
        .unwrap();

    // TOCTOU 1: battery drops below threshold (10% < 25%) before flash -> aborted!
    *bat.lock().unwrap() = 10;
    assert!(
        client
            .act(Action::Upgrade {
                pin: pin.clone(),
                download_uri: "https://cdn.fwupd.org/downloads/fw.cab".into(),
            })
            .await
            .is_err()
    );
    *bat.lock().unwrap() = 80;

    // TOCTOU 2: version changed externally -> aborted!
    *version.lock().unwrap() = "03.06".into();
    assert!(
        client
            .act(Action::Upgrade {
                pin,
                download_uri: "https://cdn.fwupd.org/downloads/fw.cab".into(),
            })
            .await
            .is_err()
    );

    let _ = fs::remove_dir_all(&sysfs);
    assert_eq!(
        *calls.lock().unwrap(),
        [
            ("meta lvfs <lvfs/> JCAT".to_owned(), true),
            ("install 0123456789abcdef MSCF-REMOTE".to_owned(), true),
        ]
    );
}

#[tokio::test]
async fn missing_fwupd_reports_no_service() {
    let bus = PrivateBus::start();
    let sysfs = desktop_sysfs();
    let client = Bus::over(bus.connect().await, sysfs.clone(), Arc::new(FakePayloads));
    assert_eq!(client.read().await, Err(Trouble::NoService));
    let _ = fs::remove_dir_all(&sysfs);
}
