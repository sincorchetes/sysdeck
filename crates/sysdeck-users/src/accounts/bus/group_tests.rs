//! Group actions over `org.sysdeck.Groups1` on a private bus.

use std::sync::{Arc, Mutex};

use sysdeck_core::wire::{GROUPS_NAME, GROUPS_PATH};
use sysdeck_testutil::PrivateBus;
use zbus::{fdo, interface};

use super::*;

type GroupCalls = Arc<Mutex<Vec<(String, bool)>>>;

struct FakeGroups {
    calls: GroupCalls,
    fail: bool,
}

#[interface(name = "org.sysdeck.Groups1")]
impl FakeGroups {
    fn create_group(&self, name: String, interactive: bool) -> fdo::Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push((format!("create {name}"), interactive));
        if self.fail {
            return Err(fdo::Error::AccessDenied("Not authorized".into()));
        }
        Ok(())
    }

    fn delete_group(&self, name: String, interactive: bool) -> fdo::Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push((format!("delete {name}"), interactive));
        Ok(())
    }

    fn add_member(&self, group: String, user: String, interactive: bool) -> fdo::Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push((format!("add {group} {user}"), interactive));
        Ok(())
    }

    fn remove_member(&self, group: String, user: String, interactive: bool) -> fdo::Result<()> {
        self.calls
            .lock()
            .unwrap()
            .push((format!("remove {group} {user}"), interactive));
        Ok(())
    }
}

#[tokio::test]
async fn group_actions_go_to_groupd_with_polkit_allowed_to_ask() {
    let bus = PrivateBus::start();
    let calls = GroupCalls::default();
    let _service = bus
        .builder()
        .name(GROUPS_NAME)
        .serve_at(
            GROUPS_PATH,
            FakeGroups {
                calls: calls.clone(),
                fail: false,
            },
        )
        .build()
        .await
        .unwrap();
    let client = Bus::over(bus.connect().await, std::env::temp_dir());
    client
        .act(Action::CreateGroup {
            name: "music".into(),
        })
        .await
        .unwrap();
    client
        .act(Action::Members {
            group: "music".into(),
            add: vec!["ana".into()],
            remove: vec!["bob".into()],
        })
        .await
        .unwrap();
    client
        .act(Action::DeleteGroup {
            name: "music".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        *calls.lock().unwrap(),
        [
            ("create music".to_owned(), true),
            ("add music ana".to_owned(), true),
            ("remove music bob".to_owned(), true),
            ("delete music".to_owned(), true),
        ]
    );
}

#[tokio::test]
async fn a_missing_group_service_is_told_apart_from_accounts_service() {
    let bus = PrivateBus::start();
    let client = Bus::over(bus.connect().await, std::env::temp_dir());
    assert_eq!(
        client
            .act(Action::CreateGroup {
                name: "music".into()
            })
            .await,
        Err(Trouble::NoGroupService)
    );
}
