//! The service on a private bus with a folder of its own and an applier that only counts; and
//! the packaging, which must not drift from the code.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_audit::Journal;
use sysdeck_authz::{
    AuthError, Details,
    testing::{Scripted, assert_told},
};
use sysdeck_core::{
    daemon::{apply_netplan, confirm_netplan, netplan_interfaces, revert_netplan},
    grant,
    netplan::{CONFIRM_SECONDS, Change},
    wire::{ACTION_NETWORK_MANAGE, ACTION_NETWORK_READ, NETWORK_NAME, NETWORK_PATH, NETWORK_USER},
};
use sysdeck_netd::{apply::Apply, files::Disk, service::NetworkService, trial::Trial};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

const YAML: &str = "# mine\nnetwork:\n  version: 2\n  ethernets:\n    ens3:\n      dhcp4: true\n";

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

/// Remembers what it was asked to apply, and fails when told to.
#[derive(Clone, Default)]
struct Counting {
    applied: Arc<Mutex<Vec<String>>>,
    fail: bool,
}

impl Apply for Counting {
    async fn apply(&self, interface: &str) -> Result<(), String> {
        self.applied.lock().unwrap().push(interface.to_owned());
        match self.fail {
            true if self.applied.lock().unwrap().len() == 1 => Err("bad".into()),
            _ => Ok(()),
        }
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    folder: PathBuf,
    applier: Counting,
    told: Arc<Mutex<Vec<Details>>>,
}

impl Rig {
    fn file(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join(name)).unwrap_or_default()
    }
}

async fn rig(name: &str, window: Duration, fail: bool, answer: Result<(), AuthError>) -> Rig {
    let root = std::env::temp_dir().join(format!("sysdeck-net-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (folder, state) = (root.join("netplan"), root.join("state"));
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&state).unwrap();
    fs::write(folder.join("50-x.yaml"), YAML).unwrap();
    let applier = Counting {
        fail,
        ..Counting::default()
    };
    let trial = Trial::new(Disk::new(&folder, &state), applier.clone(), window);
    let authorizer = Scripted::new(answer);
    let told = authorizer.told.clone();
    let service = NetworkService::new(trial, authorizer, Lines::default());
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name(NETWORK_NAME)
        .serve_at(NETWORK_PATH, service)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Rig {
        _bus: bus,
        _server: server,
        client,
        folder,
        applier,
        told,
    }
}

const LONG: Duration = Duration::from_secs(30);

fn off() -> Change {
    Change::SetEnabled("ens3".into(), false)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_is_applied_and_kept_when_confirmed() {
    let rig = rig("confirm", LONG, false, Ok(())).await;
    let found = netplan_interfaces(&rig.client, false).await.unwrap();
    assert_eq!(found[0].name, "ens3");
    let seconds = apply_netplan(&rig.client, &off(), true).await.unwrap();
    assert_eq!(seconds, CONFIRM_SECONDS);
    assert!(rig.file("50-x.yaml").contains("activation-mode"));
    assert!(
        apply_netplan(&rig.client, &off(), true).await.is_err(),
        "one at a time"
    );
    confirm_netplan(&rig.client).await.unwrap();
    assert!(rig.file("50-x.yaml").contains("activation-mode"));
    assert!(confirm_netplan(&rig.client).await.is_err());
    assert_eq!(*rig.applier.applied.lock().unwrap(), ["ens3"]);
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    assert_told(&rig.told, 0, &[], policy, ACTION_NETWORK_READ);
    let said = off().described();
    assert_eq!(said, "set-enabled ens3 off");
    let change = [("change", said.as_str()), ("interface", "ens3")];
    assert_told(&rig.told, 1, &change, policy, ACTION_NETWORK_MANAGE);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_nobody_confirms_is_put_back() {
    let rig = rig("expire", Duration::from_millis(100), false, Ok(())).await;
    apply_netplan(&rig.client, &off(), true).await.unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(rig.file("50-x.yaml"), YAML, "comments and all");
    assert_eq!(rig.applier.applied.lock().unwrap().len(), 2);
    assert!(confirm_netplan(&rig.client).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_file_is_taken_away_when_reverted() {
    let rig = rig("revert", LONG, false, Ok(())).await;
    let vlan = Change::AddVlan {
        name: "ens3.5".into(),
        link: "ens3".into(),
        id: 5,
    };
    apply_netplan(&rig.client, &vlan, true).await.unwrap();
    assert!(rig.file("90-sysdeck.yaml").contains("vlans"));
    revert_netplan(&rig.client).await.unwrap();
    assert!(!rig.folder.join("90-sysdeck.yaml").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_applied_is_put_back_at_once() {
    let rig = rig("fail", LONG, true, Ok(())).await;
    assert!(apply_netplan(&rig.client, &off(), true).await.is_err());
    assert_eq!(rig.file("50-x.yaml"), YAML);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_authorization_nothing_is_read_or_written() {
    let rig = rig("denied", LONG, false, Err(AuthError::NotAuthorized)).await;
    assert!(netplan_interfaces(&rig.client, true).await.is_err());
    assert!(apply_netplan(&rig.client, &off(), true).await.is_err());
    assert_eq!(rig.file("50-x.yaml"), YAML);
    assert!(rig.applier.applied.lock().unwrap().is_empty());
}

/// The files of netplan as they are before `sysdeck-grant enable netd`: not the service's to read,
/// or to read and not to write. The answer has a name of its own, which the panel knows.
#[tokio::test(flavor = "multi_thread")]
async fn files_that_were_not_given_to_the_service_are_said_by_the_name_of_the_error() {
    use std::os::unix::fs::PermissionsExt;
    let shut = |path: &std::path::Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let rig = rig("ungranted", LONG, false, Ok(())).await;
    shut(&rig.folder.join("50-x.yaml"), 0o000);
    let unread = netplan_interfaces(&rig.client, true).await.unwrap_err();
    assert!(grant::NETWORK.is_refusal(&unread), "{unread:?}");
    let unread = apply_netplan(&rig.client, &off(), true).await.unwrap_err();
    assert!(grant::NETWORK.is_refusal(&unread), "{unread:?}");

    shut(&rig.folder.join("50-x.yaml"), 0o444);
    shut(&rig.folder, 0o555);
    assert!(netplan_interfaces(&rig.client, true).await.is_ok());
    let unwritten = apply_netplan(&rig.client, &off(), true).await.unwrap_err();
    assert!(grant::NETWORK.is_refusal(&unwritten), "{unwritten:?}");
    shut(&rig.folder, 0o755);
    assert_eq!(rig.file("50-x.yaml"), YAML);
    assert!(rig.applier.applied.lock().unwrap().is_empty());
}

#[test]
fn the_unit_the_actions_and_the_rule_match_the_code() {
    let unit = include_str!("../../../packaging/systemd/sysdeck-netd.service.in");
    for line in [
        format!("User={NETWORK_USER}"),
        "CapabilityBoundingSet=".to_owned(),
        "ReadWritePaths=-/etc/netplan".to_owned(),
    ] {
        assert!(unit.lines().any(|l| l == line), "{line}");
    }
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    for id in [ACTION_NETWORK_READ, ACTION_NETWORK_MANAGE] {
        let declared = policy
            .split(&format!("<action id=\"{id}\">"))
            .nth(1)
            .and_then(|rest| rest.split("</action>").next())
            .expect("declared");
        assert!(
            declared.contains(&format!("unix-user:{NETWORK_USER}")),
            "{id}"
        );
    }
    let rule = include_str!("../../../packaging/polkit-rules.js");
    assert!(rule.contains(&format!("subject.user != \"{NETWORK_USER}\"")));
    assert!(rule.contains("netplan-configure.service"));
    // The unit is only restarted, and the rule lets nothing else be done to it.
    let apply = include_str!("../src/apply.rs");
    assert!(apply.contains(".call(\"RestartUnit\", &(UNIT, \"replace\"))"));
    assert!(!apply.contains("\"StopUnit\"") && !apply.contains("\"ReloadUnit\""));
    assert!(rule.contains("action.lookup(\"verb\") == \"restart\""));
}
