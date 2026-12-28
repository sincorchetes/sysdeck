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
        if self.fail {
            // What the service answers when its write is refused.
            return Err(sysdeck_core::grant::GROUPS.refused());
        }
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
async fn a_service_that_was_not_given_its_files_is_told_with_the_command_in_both_languages() {
    let bus = PrivateBus::start();
    let service = FakeGroups {
        calls: GroupCalls::default(),
        fail: true,
    };
    let _service = bus
        .builder()
        .name(GROUPS_NAME)
        .serve_at(GROUPS_PATH, service)
        .build()
        .await
        .unwrap();
    let client = Bus::over(bus.connect().await, std::env::temp_dir());
    let name = "music".to_owned();
    let ungranted = client.act(Action::DeleteGroup { name: name.clone() }).await;
    assert_eq!(ungranted, Err(Trouble::NotGranted));
    // Any other refusal keeps the words of the service.
    let denied = client.act(Action::CreateGroup { name }).await;
    assert_eq!(denied, Err(Trouble::Other("Not authorized".into())));

    assert_eq!(
        crate::draw::trouble_text(&Trouble::NotGranted),
        "sysdeck-groupd has not been given the group files. As root, run: sysdeck-grant enable \
         groupd"
    );
    let spanish = rust_i18n::t!("not_granted", locale = "es-ES", command = "sysdeck-grant x");
    assert_eq!(
        spanish,
        "A sysdeck-groupd no se le han dado los archivos de grupos. Como root, ejecuta: \
         sysdeck-grant x"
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
