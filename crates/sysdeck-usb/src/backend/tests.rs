//! Integration tests for `org.usbguard1` and `org.freedesktop.bolt` on a private D-Bus.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_testutil::PrivateBus;
use zbus::{
    OwnedObjectPath, fdo, interface,
    message::{Flags, Header},
};

use super::{
    bolt::{BOLT_ROOT, BOLT_SERVICE},
    bus::{GUARD_DEVICES_PATH, GUARD_SERVICE},
    *,
};
use crate::model::{BoltState, BoltStatus, GuardTarget, UsbGuardState};

type Calls = Arc<Mutex<Vec<(String, bool)>>>;

fn interactive(header: &Header<'_>) -> bool {
    header
        .primary()
        .flags()
        .contains(Flags::ALLOW_INTERACTIVE_AUTH)
}

fn fake_sysfs() -> PathBuf {
    let root = std::env::temp_dir().join(format!("sysdeck-usb-bus-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dev = root.join("bus/usb/devices/1-2");
    fs::create_dir_all(&dev).unwrap();
    fs::write(dev.join("idVendor"), "04f2\n").unwrap();
    fs::write(dev.join("idProduct"), "b6d9\n").unwrap();
    fs::write(dev.join("product"), "Camera\n").unwrap();
    root
}

struct FakeGuard {
    require_interactive: Arc<Mutex<bool>>,
    shifted: Arc<Mutex<bool>>,
    calls: Calls,
}

#[interface(name = "org.usbguard.Devices1")]
impl FakeGuard {
    #[zbus(name = "listDevices")]
    fn list_devices(
        &self,
        _query: String,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<(u32, String)>> {
        let ask = interactive(&header);
        if *self.require_interactive.lock().unwrap() && !ask {
            return Err(fdo::Error::AccessDenied("polkit required".into()));
        }
        *self.require_interactive.lock().unwrap() = false;
        let rule = if *self.shifted.lock().unwrap() {
            r#"block id 1050:0407 serial "" name "Other" hash "h9" via-port "1-2""#
        } else {
            r#"allow id 04f2:b6d9 serial "" name "Camera" hash "h1" via-port "1-2""#
        };
        Ok(vec![(4, rule.into())])
    }

    #[zbus(name = "applyDevicePolicy")]
    fn apply_device_policy(
        &self,
        id: u32,
        target: u32,
        permanent: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> u32 {
        self.calls.lock().unwrap().push((
            format!("policy {id} {target} {permanent}"),
            interactive(&header),
        ));
        0
    }
}

struct FakeBoltManager(Calls);

#[interface(name = "org.freedesktop.bolt1.Manager")]
impl FakeBoltManager {
    #[zbus(property)]
    fn security_level(&self) -> String {
        "user".into()
    }
    #[zbus(property)]
    fn auth_mode(&self) -> String {
        "enabled".into()
    }
    fn list_devices(&self) -> Vec<OwnedObjectPath> {
        vec![
            OwnedObjectPath::try_from("/org/freedesktop/bolt/devices/aabbccdd").unwrap(),
            OwnedObjectPath::try_from("/org/evil/devices/bad").unwrap(),
        ]
    }
    fn list_domains(&self) -> Vec<OwnedObjectPath> {
        vec![OwnedObjectPath::try_from("/org/freedesktop/bolt/domains/domain0").unwrap()]
    }
    fn enroll_device(
        &self,
        uid: String,
        policy: String,
        _flags: String,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        self.0
            .lock()
            .unwrap()
            .push((format!("enroll {uid} {policy}"), interactive(&header)));
        OwnedObjectPath::try_from("/org/freedesktop/bolt/devices/aabbccdd").unwrap()
    }
}

struct FakeBoltDomain;

#[interface(name = "org.freedesktop.bolt1.Domain")]
impl FakeBoltDomain {
    #[zbus(property)]
    fn iommu(&self) -> bool {
        true
    }
}

struct FakeBoltDevice(Calls);

#[interface(name = "org.freedesktop.bolt1.Device")]
impl FakeBoltDevice {
    #[zbus(property)]
    fn uid(&self) -> String {
        "aabbccdd".into()
    }
    #[zbus(property)]
    fn name(&self) -> String {
        "TB4 Dock".into()
    }
    #[zbus(property)]
    fn vendor(&self) -> String {
        "CalDigit".into()
    }
    #[zbus(property, name = "Type")]
    fn kind(&self) -> String {
        "peripheral".into()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        "connected".into()
    }
    #[zbus(property)]
    fn stored(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn policy(&self) -> String {
        "default".into()
    }
    #[zbus(property)]
    fn generation(&self) -> u32 {
        4
    }
    fn authorize(&self, _flags: String, #[zbus(header)] header: Header<'_>) {
        self.0
            .lock()
            .unwrap()
            .push(("bolt_auth".into(), interactive(&header)));
    }
}

#[tokio::test]
async fn polls_never_prompt_while_actions_authenticate_and_guard_against_id_shifts() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let req_auth = Arc::new(Mutex::new(true));
    let shifted = Arc::new(Mutex::new(false));
    let _g = bus
        .builder()
        .name(GUARD_SERVICE)
        .serve_at(
            GUARD_DEVICES_PATH,
            FakeGuard {
                require_interactive: req_auth.clone(),
                shifted: shifted.clone(),
                calls: calls.clone(),
            },
        )
        .build()
        .await
        .unwrap();
    let _b = bus
        .builder()
        .name(BOLT_SERVICE)
        .serve_at(BOLT_ROOT, FakeBoltManager(calls.clone()))
        .serve_at("/org/freedesktop/bolt/domains/domain0", FakeBoltDomain)
        .serve_at(
            "/org/freedesktop/bolt/devices/aabbccdd",
            FakeBoltDevice(calls.clone()),
        )
        .build()
        .await
        .unwrap();
    let sysfs = fake_sysfs();
    let client = Bus::over(bus.connect().await, sysfs.clone());

    // 1. Non-interactive poll sees Locked USBGuard, still returns sysfs USB + Bolt peripheral!
    let snap = client.read().await.unwrap();
    assert_eq!(snap.usbguard, UsbGuardState::Locked);
    assert_eq!(snap.usb.len(), 1);
    let BoltState::Active { devices, iommu, .. } = &snap.bolt else {
        panic!("expected Bolt Active");
    };
    assert_eq!(*iommu, Some(true));
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].status, BoltStatus::Connected);

    // 2. Deliberate `UnlockGuard` authenticates interactively, then `read()` merges USBGuard.
    client.act(Action::UnlockGuard).await.unwrap();
    let snap = client.read().await.unwrap();
    assert_eq!(snap.usbguard, UsbGuardState::Active);
    let pin = UsbGuardPin::of(&snap.usb[0]).unwrap();
    client
        .act(Action::UsbPolicy {
            pin: pin.clone(),
            target: GuardTarget::Block,
            permanent: false,
        })
        .await
        .unwrap();

    // 3. Anti-TOCTOU: if sequential ID 4 shifted to another device, policy call aborts!
    *shifted.lock().unwrap() = true;
    assert!(
        client
            .act(Action::UsbPolicy {
                pin,
                target: GuardTarget::Reject,
                permanent: false,
            })
            .await
            .is_err()
    );

    // 4. Thunderbolt authorize & enroll pass anti-TOCTOU UID check.
    let bolt_pin = BoltPin {
        object_path: "/org/freedesktop/bolt/devices/aabbccdd".into(),
        uid: "aabbccdd".into(),
    };
    client
        .act(Action::BoltAuthorize {
            pin: bolt_pin.clone(),
        })
        .await
        .unwrap();
    client
        .act(Action::BoltEnroll { pin: bolt_pin })
        .await
        .unwrap();
    let _ = fs::remove_dir_all(&sysfs);

    assert_eq!(
        *calls.lock().unwrap(),
        [
            ("policy 4 1 false".to_owned(), true),
            ("bolt_auth".to_owned(), true),
            ("enroll aabbccdd default".to_owned(), true),
        ]
    );
}
