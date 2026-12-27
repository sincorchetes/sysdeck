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
    assert_told(
        &rig.told,
        0,
        &[("profile", "laptop"), ("count", count.as_str())],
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

#[test]
fn the_unit_and_the_action_match_the_code() {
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
