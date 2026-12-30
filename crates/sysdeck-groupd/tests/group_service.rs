//! Integration test: `sysdeck-core`'s client against `GroupService` on a private bus, with a
//! scripted authorizer, a system of its own on disk and a journal the test reads back.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_audit::Journal;
use sysdeck_authz::{
    AuthError, Authorizer,
    testing::{Scripted, assert_told},
};
use sysdeck_core::{
    daemon::{add_member, create_group, delete_group, remove_member},
    grant,
    wire::{ACTION_GROUPS, GROUPS_NAME, GROUPS_PATH},
};
use sysdeck_groupd::{files::Disk, service::GroupService};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

const PASSWD: &str = "root:x:0:0:r:/root:/bin/sh\nana:x:1000:100:Ana:/home/ana:/bin/sh\n";
const GROUP: &str = "root:x:0:\nwheel:x:1:ana\ndialout:x:17:\nusers:x:100:\n";

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    root: PathBuf,
    lines: Lines,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Rig {
    async fn start(label: &str, authorizer: impl Authorizer + Send + Sync + 'static) -> Self {
        let root =
            std::env::temp_dir().join(format!("sysdeck-groups-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::create_dir_all(root.join("var/lib/sysdeck-group")).unwrap();
        fs::write(root.join("etc/passwd"), PASSWD).unwrap();
        fs::write(root.join("etc/group"), GROUP).unwrap();
        let bus = PrivateBus::start();
        let lines = Lines::default();
        let service = GroupService::new(Disk::under(&root), authorizer, lines.clone());
        let server = bus
            .builder()
            .name(GROUPS_NAME)
            .serve_at(GROUPS_PATH, service)
            .build()
            .await
            .unwrap();
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            root,
            lines,
        }
    }

    fn group(&self) -> String {
        fs::read_to_string(self.root.join("etc/group")).unwrap()
    }

    fn last_line(&self) -> String {
        self.lines.0.lock().unwrap().last().cloned().unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_a_yes_from_polkit_a_group_is_made_filled_emptied_and_deleted() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start("yes", authorizer).await;
    create_group(&rig.client, "team", true).await.unwrap();
    assert!(rig.group().ends_with("team:x:1000:\n"));
    assert!(rig.last_line().contains("create group team") && rig.last_line().ends_with("done"));
    add_member(&rig.client, "team", "ana", true).await.unwrap();
    add_member(&rig.client, "dialout", "ana", true)
        .await
        .unwrap();
    assert!(
        rig.group().contains("team:x:1000:ana\n") && rig.group().contains("dialout:x:17:ana\n")
    );
    remove_member(&rig.client, "team", "ana", true)
        .await
        .unwrap();
    delete_group(&rig.client, "team", true).await.unwrap();
    assert!(!rig.group().contains("team"));
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 5, "each change is asked for");
    assert!(
        asked
            .iter()
            .all(|(_, action, i)| action == ACTION_GROUPS && *i)
    );
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    let changes = [
        "create group team",
        "add ana to group team",
        "add ana to group dialout",
        "remove ana from group team",
        "delete group team",
    ];
    for (at, change) in changes.into_iter().enumerate() {
        assert_told(&told, at, &[("change", change)], policy, ACTION_GROUPS);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_authentication_nothing_is_touched() {
    for refusal in [AuthError::NotAuthorized, AuthError::AuthenticationRequired] {
        let rig = Rig::start("no", Scripted::new(Err(refusal))).await;
        assert!(create_group(&rig.client, "team", false).await.is_err());
        assert!(
            add_member(&rig.client, "dialout", "ana", false)
                .await
                .is_err()
        );
        assert_eq!(rig.group(), GROUP);
        assert!(rig.last_line().contains("refused"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_rules_refuse_is_refused_before_polkit_is_asked() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start("rules", authorizer).await;
    let results = [
        add_member(&rig.client, "wheel", "ana", true).await,
        add_member(&rig.client, "dialout", "root", true).await,
        add_member(&rig.client, "dialout", "ghost", true).await,
        create_group(&rig.client, "root", true).await,
        create_group(&rig.client, "Bad Name", true).await,
        create_group(&rig.client, "users", true).await,
        delete_group(&rig.client, "dialout", true).await,
        delete_group(&rig.client, "nope", true).await,
    ];
    assert!(results.iter().all(Result::is_err), "{results:?}");
    assert!(asked.lock().unwrap().is_empty());
    assert_eq!(rig.group(), GROUP);
    assert!(rig.last_line().contains("delete group nope"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_group_of_administrators_cannot_be_changed_even_with_a_yes() {
    let rig = Rig::start("wheel", Scripted::new(Ok(()))).await;
    assert!(add_member(&rig.client, "wheel", "ana", true).await.is_err());
    assert!(
        remove_member(&rig.client, "wheel", "ana", true)
            .await
            .is_err()
    );
    assert!(rig.group().contains("wheel:x:1:ana\n"));
}

/// The group file as it is before `sysdeck-grant enable groupd`: not the service's to write. The
/// answer has a name of its own, which the panel knows.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_was_not_given_to_the_service_is_said_by_the_name_of_the_error() {
    use std::os::unix::fs::PermissionsExt;
    let rig = Rig::start("ungranted", Scripted::new(Ok(()))).await;
    let file = rig.root.join("etc/group");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
    let refused = create_group(&rig.client, "team", true).await.unwrap_err();
    assert!(grant::GROUPS.is_refusal(&refused), "{refused:?}");
    assert!(refused.to_string().contains("sysdeck-grant enable groupd"));
    assert_eq!(rig.group(), GROUP);
    fs::remove_file(&file).unwrap();
    let missing = create_group(&rig.client, "team", true).await.unwrap_err();
    assert!(!grant::GROUPS.is_refusal(&missing), "{missing:?}");
    assert!(missing.to_string().contains("are not there"), "{missing}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_journal_says_who_asked_and_never_what_it_cannot_print() {
    let rig = Rig::start("journal", Scripted::new(Ok(()))).await;
    let _ = create_group(&rig.client, "bad\nname\u{1b}[31m", true).await;
    let line = rig.last_line();
    assert!(!line.contains('\n') && !line.contains('\u{1b}'), "{line:?}");
    assert!(line.contains("refused"), "{line}");
}
