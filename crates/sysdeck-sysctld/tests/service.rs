//! The service on a private bus, writing a file of the test's own; and the unit and the polkit
//! action, which must not drift from the code.

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use sysdeck_audit::Journal;
use sysdeck_authz::{
    AuthError, Details,
    testing::{Scripted, assert_told},
};
use sysdeck_core::{
    daemon::write_sysctl,
    grant,
    sysctl::{FILE_PATH, Settings, builtin},
    wire::{ACTION_SYSCTL, SYSCTL_NAME, SYSCTL_PATH, SYSCTL_USER},
};
use sysdeck_sysctld::service::SysctlService;
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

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
    file: PathBuf,
    lines: Lines,
    told: Arc<Mutex<Vec<Details>>>,
}

async fn rig(name: &str, answer: Result<(), AuthError>) -> Rig {
    let file = std::env::temp_dir().join(format!("sysdeck-sysctl-{name}-{}", std::process::id()));
    fs::write(&file, "old and much longer than nothing\n").unwrap();
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let authorizer = Scripted::new(answer);
    let told = authorizer.told.clone();
    let service = SysctlService::new(&file, authorizer, lines.clone());
    let server = bus
        .builder()
        .name(SYSCTL_NAME)
        .serve_at(SYSCTL_PATH, service)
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
        told,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_replaces_what_the_file_held() {
    let rig = rig("write", Ok(())).await;
    let settings = builtin("laptop").unwrap();
    write_sysctl(&rig.client, "laptop", &settings, true)
        .await
        .unwrap();
    let text = fs::read_to_string(&rig.file).unwrap();
    assert!(text.contains("# profile: laptop\n"), "{text}");
    assert!(text.contains("-vm.swappiness = 30\n"), "{text}");
    assert!(!text.contains("old"), "{text}");
    assert!(rig.lines.0.lock().unwrap()[0].contains("vm.swappiness=30"));
    let count = settings.len().to_string();
    let list: Vec<_> = settings.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let list = list.join(" ");
    assert!(list.contains("vm.swappiness=30"), "{list}");
    assert_told(
        &rig.told,
        0,
        &[
            ("profile", "laptop"),
            ("count", count.as_str()),
            ("settings", list.as_str()),
        ],
        include_str!("../../../data/polkit/org.sysdeck.policy"),
        ACTION_SYSCTL,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn one_setting_that_is_not_allowed_writes_nothing() {
    let rig = rig("refused-key", Ok(())).await;
    let mut settings = Settings::new();
    settings.insert("vm.swappiness".into(), "10".into());
    settings.insert("kernel.core_pattern".into(), "|/tmp/x".into());
    assert!(
        write_sysctl(&rig.client, "mine", &settings, true)
            .await
            .is_err()
    );
    assert!(fs::read_to_string(&rig.file).unwrap().starts_with("old"));
    assert!(!rig.lines.0.lock().unwrap()[0].contains("core_pattern"));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_authorization_nothing_is_written() {
    let rig = rig("denied", Err(AuthError::NotAuthorized)).await;
    let settings = builtin("laptop").unwrap();
    assert!(
        write_sysctl(&rig.client, "laptop", &settings, true)
            .await
            .is_err()
    );
    assert!(fs::read_to_string(&rig.file).unwrap().starts_with("old"));
}

/// The file as it is before `sysdeck-grant enable sysctld`, root's alone, or not there at all: the
/// answer has a name of its own, which the panel knows.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_was_not_given_to_the_service_is_said_by_the_name_of_the_error() {
    use std::os::unix::fs::PermissionsExt;
    let rig = rig("ungranted", Ok(())).await;
    let settings = builtin("laptop").unwrap();
    fs::set_permissions(&rig.file, fs::Permissions::from_mode(0o444)).unwrap();
    let refused = write_sysctl(&rig.client, "laptop", &settings, true)
        .await
        .unwrap_err();
    assert!(grant::SYSCTL.is_refusal(&refused), "{refused:?}");
    assert!(refused.to_string().contains("sysdeck-grant enable sysctld"));
    assert!(fs::read_to_string(&rig.file).unwrap().starts_with("old"));

    fs::remove_file(&rig.file).unwrap();
    let missing = write_sysctl(&rig.client, "laptop", &settings, true)
        .await
        .unwrap_err();
    assert!(grant::SYSCTL.is_refusal(&missing), "{missing:?}");
    assert!(!rig.file.exists(), "the service makes no file");
}

#[test]
fn the_unit_and_the_action_match_the_code() {
    // The file is made at install for root alone, so that the unit starts, and it is the grant
    // that gives it to the service.
    let made = include_str!("../../../packaging/tmpfiles.conf");
    assert!(made.lines().any(|l| l == format!("f {FILE_PATH} - - - -")));
    let rules = || made.lines().filter(|l| !l.starts_with('#'));
    assert!(
        rules().all(|l| !l.contains(SYSCTL_USER)),
        "given at install"
    );
    let given = include_str!("../../../packaging/grants/sysctld.conf");
    let rule = format!("z {FILE_PATH} 0664 root {SYSCTL_USER} -");
    assert!(given.lines().any(|l| l == rule), "{rule}");
    let unit = include_str!("../../../packaging/systemd/sysdeck-sysctld.service.in");
    for line in [
        format!("User={SYSCTL_USER}"),
        "CapabilityBoundingSet=".to_owned(),
        format!("ReadWritePaths={FILE_PATH}"),
    ] {
        assert!(unit.lines().any(|l| l == line), "{line}");
    }
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    let declared = policy
        .split(&format!("<action id=\"{ACTION_SYSCTL}\">"))
        .nth(1)
        .and_then(|rest| rest.split("</action>").next())
        .expect("declared");
    assert!(declared.contains(&format!("unix-user:{SYSCTL_USER}")));
}
