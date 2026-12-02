use sysdeck_testutil::PrivateBus;
use zbus::{Variant, interface};

use super::*;

fn var<'a, T: Into<Variant<'a>>>(value: T) -> OwnedVariant {
    OwnedVariant::try_from(value.into()).unwrap()
}

fn device(address: &str, alias: &str, paired: bool, connected: bool, uuids: &[&str]) -> Properties {
    HashMap::from([
        ("Address".to_owned(), var(address)),
        ("Alias".to_owned(), var(alias)),
        ("Paired".to_owned(), var(paired)),
        ("Connected".to_owned(), var(connected)),
        (
            "UUIDs".to_owned(),
            var(uuids
                .iter()
                .map(|u| (*u).to_owned())
                .collect::<Vec<String>>()),
        ),
    ])
}

fn objects(devices: Vec<(&str, Properties)>) -> Objects {
    devices
        .into_iter()
        .map(|(path, properties)| {
            (
                OwnedObjectPath::try_from(path).unwrap(),
                HashMap::from([(DEVICE.to_owned(), properties)]),
            )
        })
        .collect()
}

const PHONE: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_01";
const OTHER: &str = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_02";

#[test]
fn only_paired_devices_that_take_files_are_offered() {
    let found = peers(&objects(vec![
        (
            PHONE,
            device("AA:BB:CC:DD:EE:01", "Phone", true, false, &[OBJECT_PUSH]),
        ),
        (
            OTHER,
            device(
                "AA:BB:CC:DD:EE:02",
                "Speaker",
                true,
                false,
                &["0000110b-0000-1000-8000-00805f9b34fb"],
            ),
        ),
        (
            "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_03",
            device(
                "AA:BB:CC:DD:EE:03",
                "Stranger",
                false,
                false,
                &[OBJECT_PUSH],
            ),
        ),
    ]));
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].name.as_str(), found[0].address.as_str()),
        ("Phone", "AA:BB:CC:DD:EE:01")
    );
}

#[test]
fn the_profile_is_found_whatever_the_case() {
    let upper = OBJECT_PUSH.to_uppercase();
    let found = peers(&objects(vec![(
        PHONE,
        device("AA:BB:CC:DD:EE:01", "P", true, false, &[&upper]),
    )]));
    assert_eq!(found.len(), 1);
}

#[test]
fn the_connected_come_first_and_then_by_name() {
    let found = peers(&objects(vec![
        (
            PHONE,
            device("AA:BB:CC:DD:EE:01", "Zed", true, false, &[OBJECT_PUSH]),
        ),
        (
            OTHER,
            device("AA:BB:CC:DD:EE:02", "Ann", true, false, &[OBJECT_PUSH]),
        ),
        (
            "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_03",
            device("AA:BB:CC:DD:EE:03", "Mid", true, true, &[OBJECT_PUSH]),
        ),
    ]));
    let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Mid", "Ann", "Zed"]);
}

#[test]
fn a_name_chosen_by_the_device_is_cleaned_and_bounded_and_a_bad_address_leaves_it_out() {
    let long = format!("a\u{1b}[2J{}", "x".repeat(200));
    let found = peers(&objects(vec![
        (
            PHONE,
            device("AA:BB:CC:DD:EE:01", &long, true, false, &[OBJECT_PUSH]),
        ),
        (
            OTHER,
            device("not an address", "Bad", true, false, &[OBJECT_PUSH]),
        ),
    ]));
    assert_eq!(found.len(), 1);
    assert!(found[0].name.starts_with("a?[2J"));
    assert_eq!(found[0].name.chars().count(), MAX_NAME);
}

#[test]
fn a_device_without_a_name_is_shown_by_its_address_and_objects_outside_bluez_are_ignored() {
    let mut nameless = device("AA:BB:CC:DD:EE:01", "x", true, false, &[OBJECT_PUSH]);
    nameless.remove("Alias");
    let found = peers(&objects(vec![
        (PHONE, nameless),
        (
            "/org/other/dev",
            device("AA:BB:CC:DD:EE:02", "Other", true, false, &[OBJECT_PUSH]),
        ),
    ]));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "AA:BB:CC:DD:EE:01");
}

#[test]
fn no_more_than_the_most_are_offered() {
    let many: Vec<(String, Properties)> = (0..MAX_PEERS + 10)
        .map(|n| {
            (
                format!("/org/bluez/hci0/dev_{n}"),
                device(
                    "AA:BB:CC:DD:EE:01",
                    &format!("d{n:03}"),
                    true,
                    false,
                    &[OBJECT_PUSH],
                ),
            )
        })
        .collect();
    let all = many
        .iter()
        .map(|(path, p)| {
            (
                OwnedObjectPath::try_from(path.as_str()).unwrap(),
                HashMap::from([(DEVICE.to_owned(), p.clone())]),
            )
        })
        .collect();
    assert_eq!(peers(&all).len(), MAX_PEERS);
}

struct FakeManager(Objects);

#[interface(name = "org.freedesktop.DBus.ObjectManager")]
impl FakeManager {
    fn get_managed_objects(&self) -> Objects {
        self.0.clone()
    }
}

#[tokio::test]
async fn the_devices_are_read_from_bluez_and_without_it_the_user_is_told() {
    let bus = PrivateBus::start();
    let alone = bus.connect().await;
    assert_eq!(devices(&alone).await, Err(Trouble::NoBluetooth));
    let _service = bus
        .builder()
        .name(SERVICE)
        .serve_at(
            "/",
            FakeManager(objects(vec![(
                PHONE,
                device("AA:BB:CC:DD:EE:01", "Phone", true, false, &[OBJECT_PUSH]),
            )])),
        )
        .build()
        .await
        .unwrap();
    let found = devices(&alone).await.unwrap();
    assert_eq!(found.len(), 1);
}
