//! Deleting a profile pinned by its uuid, against a NetworkManager on a private bus where
//! the object path of a profile is handed out again to another one.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_core::netconf::{DeleteError, Settings, delete};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, OwnedVariant, Variant, interface};

const FIRST: &str = "/org/freedesktop/NetworkManager/Settings/1";
const NEIGHBOUR: &str = "/org/freedesktop/NetworkManager/Settings/2";
const OTHER_TREE: &str = "/org/bluez/hci0";
const CONFIRMED: &str = "11111111-1111-1111-1111-111111111111";
const STRANGER: &str = "22222222-2222-2222-2222-222222222222";

type Deleted = Arc<Mutex<Vec<String>>>;

/// What a profile refuses to do, as polkit may make NetworkManager refuse.
#[derive(Clone, Copy, PartialEq)]
enum Refuses {
    Nothing,
    ToBeRead,
    ToBeDeleted,
}

struct Profile {
    uuid: Option<&'static str>,
    deleted: Deleted,
    refuses: Refuses,
}

#[derive(zbus::DBusError, Debug)]
#[zbus(prefix = "org.freedesktop.NetworkManager.Settings")]
enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    PermissionDenied(String),
}

#[interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Profile {
    fn get_settings(&self) -> Result<Settings, Refusal> {
        if self.refuses == Refuses::ToBeRead {
            return Err(Refusal::PermissionDenied("not allowed to read".into()));
        }
        let mut connection = HashMap::new();
        if let Some(uuid) = self.uuid {
            let value = OwnedVariant::try_from(Variant::from(uuid.to_owned())).unwrap();
            connection.insert("uuid".to_owned(), value);
        }
        Ok(Settings::from([("connection".to_owned(), connection)]))
    }

    fn delete(&self) -> Result<(), Refusal> {
        if self.refuses == Refuses::ToBeDeleted {
            return Err(Refusal::PermissionDenied("not allowed".into()));
        }
        self.deleted
            .lock()
            .unwrap()
            .push(self.uuid.unwrap_or("-").to_owned());
        Ok(())
    }
}

struct Rig {
    bus: PrivateBus,
    _server: Connection,
    deleted: Deleted,
}

/// A NetworkManager that serves one profile at `FIRST` (or, with `None`, nothing there: only a
/// neighbour at another path, which also makes the bus answer for the missing object).
async fn rig(uuid: Option<Option<&'static str>>, refuses: Refuses) -> Rig {
    let bus = PrivateBus::start();
    let deleted = Deleted::default();
    let neighbour = Profile {
        uuid: Some(STRANGER),
        deleted: deleted.clone(),
        refuses: Refuses::Nothing,
    };
    let mut builder = bus
        .builder()
        .name("org.freedesktop.NetworkManager")
        .serve_at(NEIGHBOUR, neighbour);
    if let Some(uuid) = uuid {
        let profile = Profile {
            uuid,
            deleted: deleted.clone(),
            refuses,
        };
        builder = builder.serve_at(FIRST, profile);
    }
    let server = builder.build().await.unwrap();
    Rig {
        bus,
        _server: server,
        deleted,
    }
}

#[tokio::test]
async fn the_profile_that_was_confirmed_is_deleted() {
    let rig = rig(Some(Some(CONFIRMED)), Refuses::Nothing).await;
    let client = rig.bus.connect().await;
    assert_eq!(delete(&client, FIRST, CONFIRMED).await, Ok(()));
    assert_eq!(*rig.deleted.lock().unwrap(), [CONFIRMED]);
}

#[tokio::test]
async fn a_path_that_now_belongs_to_another_profile_deletes_nothing() {
    let rig = rig(Some(Some(STRANGER)), Refuses::Nothing).await;
    let client = rig.bus.connect().await;
    assert_eq!(
        delete(&client, FIRST, CONFIRMED).await,
        Err(DeleteError::Changed)
    );
    assert!(rig.deleted.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_profile_that_is_gone_deletes_nothing() {
    let rig = rig(None, Refuses::Nothing).await;
    let client = rig.bus.connect().await;
    assert_eq!(
        delete(&client, FIRST, CONFIRMED).await,
        Err(DeleteError::Changed)
    );
}

#[tokio::test]
async fn a_profile_with_no_uuid_is_not_the_confirmed_one() {
    let rig = rig(Some(None), Refuses::Nothing).await;
    let client = rig.bus.connect().await;
    assert_eq!(
        delete(&client, FIRST, CONFIRMED).await,
        Err(DeleteError::Changed)
    );
    assert!(rig.deleted.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_refusal_of_networkmanager_is_its_own_reason_and_not_a_change() {
    let rig = rig(Some(Some(CONFIRMED)), Refuses::ToBeDeleted).await;
    let client = rig.bus.connect().await;
    let result = delete(&client, FIRST, CONFIRMED).await;
    assert_eq!(result, Err(DeleteError::Bus("not allowed".into())));
}

#[tokio::test]
async fn a_refusal_to_read_the_profile_is_its_own_reason_and_not_a_change_and_deletes_nothing() {
    let rig = rig(Some(Some(CONFIRMED)), Refuses::ToBeRead).await;
    let client = rig.bus.connect().await;
    let result = delete(&client, FIRST, CONFIRMED).await;
    assert_eq!(result, Err(DeleteError::Bus("not allowed to read".into())));
    assert!(rig.deleted.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_path_outside_the_settings_of_networkmanager_is_never_called() {
    let rig = rig(Some(Some(CONFIRMED)), Refuses::Nothing).await;
    let client = rig.bus.connect().await;
    let result = delete(&client, OTHER_TREE, CONFIRMED).await;
    assert!(matches!(result, Err(DeleteError::Bus(_))), "{result:?}");
    assert!(rig.deleted.lock().unwrap().is_empty());
}
