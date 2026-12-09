//! The service on a private bus, switching a file of the test's own; and the unit and the polkit
//! action, which must not drift from the code.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_audit::Journal;
use sysdeck_authz::{AuthError, Authorizer, testing::Scripted};
use sysdeck_core::{
    daemon::set_selinux_mode,
    wire::{ACTION_SELINUX_MODE, SELINUX_NAME, SELINUX_PATH, SELINUX_USER},
};
use sysdeck_selinuxd::{enforcer::Kernel, service::SelinuxService};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Journal for Lines {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

/// Says yes, and changes the mode while the user "types the password".
struct ChangesWhileAsking(PathBuf);

impl Authorizer for ChangesWhileAsking {
    async fn check(&self, _: &str, _: &str, _: bool) -> Result<(), AuthError> {
        fs::write(&self.0, "0").unwrap();
        Ok(())
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    file: PathBuf,
    lines: Lines,
}

async fn rig_with<A>(name: &str, start: &str, authorizer: impl FnOnce(&PathBuf) -> A) -> Rig
where
    A: Authorizer + Send + Sync + 'static,
{
    let file = std::env::temp_dir().join(format!("sysdeck-selinux-{name}-{}", std::process::id()));
    fs::write(&file, start).unwrap();
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let service = SelinuxService::new(Kernel::at(&file), authorizer(&file), lines.clone());
    let server = bus
        .builder()
        .name(SELINUX_NAME)
        .serve_at(SELINUX_PATH, service)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Rig {
        _bus: bus,
        _server: server,
        client,
        file,
        lines,
    }
}

async fn rig(name: &str, start: &str, answer: Result<(), AuthError>) -> Rig {
    rig_with(name, start, |_| Scripted::new(answer)).await
}

fn mode(rig: &Rig) -> String {
    fs::read_to_string(&rig.file).unwrap().trim().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn permissive_becomes_enforcing_and_it_is_written_down() {
    let rig = rig("on", "0", Ok(())).await;

    set_selinux_mode(&rig.client, true, false, true)
        .await
        .unwrap();

    assert_eq!(mode(&rig), "1");
    assert!(rig.lines.0.lock().unwrap()[0].contains("set SELinux to enforcing"));
}

#[tokio::test(flavor = "multi_thread")]
async fn enforcing_becomes_permissive() {
    let rig = rig("off", "1", Ok(())).await;

    set_selinux_mode(&rig.client, false, true, true)
        .await
        .unwrap();

    assert_eq!(mode(&rig), "0");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_authorization_nothing_is_written() {
    let rig = rig("denied", "1", Err(AuthError::NotAuthorized)).await;

    let refused = set_selinux_mode(&rig.client, false, true, true).await;

    assert!(refused.is_err());
    assert_eq!(mode(&rig), "1");
    assert!(rig.lines.0.lock().unwrap()[0].contains("refused"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mode_that_is_not_the_one_the_user_saw_asks_nothing_and_changes_nothing() {
    let rig = rig("stale", "1", Ok(())).await;

    // The user was looking at permissive and wants enforcing, but it already enforces.
    let refused = set_selinux_mode(&rig.client, true, false, true).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("changed meanwhile")
    );
    assert_eq!(mode(&rig), "1");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mode_that_changes_while_the_password_is_typed_is_not_overwritten() {
    let rig = rig_with("race", "1", |file| ChangesWhileAsking(file.clone())).await;

    let refused = set_selinux_mode(&rig.client, false, true, true).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("changed meanwhile")
    );
    assert_eq!(mode(&rig), "0", "what changed it is left as it left it");
}

#[tokio::test(flavor = "multi_thread")]
async fn asking_for_the_mode_it_already_has_is_refused() {
    let rig = rig("same", "1", Ok(())).await;

    assert!(
        set_selinux_mode(&rig.client, true, true, true)
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_selinux_it_says_so_and_creates_nothing() {
    let rig = rig("none", "1", Ok(())).await;
    fs::remove_file(&rig.file).unwrap();

    let refused = set_selinux_mode(&rig.client, false, true, true).await;

    assert!(refused.unwrap_err().to_string().contains("not running"));
    assert!(!rig.file.exists());
}

#[test]
fn the_unit_and_the_action_match_the_code() {
    let unit = include_str!("../../../packaging/systemd/sysdeck-selinuxd.service.in");
    for line in [
        format!("User={SELINUX_USER}"),
        format!("BusName={SELINUX_NAME}"),
        "CapabilityBoundingSet=CAP_MAC_ADMIN".to_owned(),
        "AmbientCapabilities=CAP_MAC_ADMIN".to_owned(),
        "ReadWritePaths=/sys/fs/selinux".to_owned(),
    ] {
        assert!(unit.lines().any(|l| l == line), "{line}");
    }
    let sysusers = include_str!("../../../packaging/sysusers.conf");
    assert!(
        sysusers
            .lines()
            .any(|l| l.starts_with(&format!("u {SELINUX_USER} ")))
    );
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    let declared = policy
        .split(&format!("<action id=\"{ACTION_SELINUX_MODE}\">"))
        .nth(1)
        .and_then(|rest| rest.split("</action>").next())
        .expect("declared");
    assert!(declared.contains(&format!("unix-user:{SELINUX_USER}")));
    assert!(
        declared.contains("<allow_active>auth_admin</allow_active>"),
        "the password is asked every time, never kept"
    );
}
