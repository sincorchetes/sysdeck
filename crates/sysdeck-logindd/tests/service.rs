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
    daemon::write_logind,
    grant,
    logind_dropin::{Dropin, FILE_PATH},
    session_power::Action,
    wire::{ACTION_LOGIND, LOGIND_NAME, LOGIND_PATH, LOGIND_USER},
};
use sysdeck_logindd::service::LogindService;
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
    let file = std::env::temp_dir().join(format!("sysdeck-logind-{name}-{}", std::process::id()));
    fs::write(&file, "old and much longer than nothing\n").unwrap();
    let bus = PrivateBus::start();
    let lines = Lines::default();
    let authorizer = Scripted::new(answer);
    let told = authorizer.told.clone();
    let service = LogindService::new(&file, authorizer, lines.clone());
    let server = bus
        .builder()
        .name(LOGIND_NAME)
        .serve_at(LOGIND_PATH, service)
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

fn suspend_on_lid() -> Dropin {
    Dropin {
        lid: Some(Action::Suspend),
        ..Dropin::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_choices_replace_what_the_file_held() {
    let rig = rig("write", Ok(())).await;

    write_logind(&rig.client, &suspend_on_lid(), true)
        .await
        .unwrap();

    let text = fs::read_to_string(&rig.file).unwrap();
    assert_eq!(Dropin::parse(&text), suspend_on_lid());
    assert!(!text.contains("old"), "{text}");
    assert!(rig.lines.0.lock().unwrap()[0].contains("HandleLidSwitch=suspend"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_question_says_each_choice_and_what_is_left_to_logind() {
    let rig = rig("told", Ok(())).await;
    let lid_only = [
        ("lid", "suspend"),
        ("lid_on_mains", "default"),
        ("idle", "default"),
        ("idle_after", "default"),
    ];
    let rest = Dropin {
        lid: None,
        lid_on_mains: Some(Action::Nothing),
        idle: Some((Action::Suspend, 20)),
    };
    let the_rest = [
        ("lid", "default"),
        ("lid_on_mains", "ignore"),
        ("idle", "suspend"),
        ("idle_after", "20min"),
    ];

    write_logind(&rig.client, &suspend_on_lid(), true)
        .await
        .unwrap();
    write_logind(&rig.client, &rest, true).await.unwrap();

    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    assert_told(&rig.told, 0, &lid_only, policy, ACTION_LOGIND);
    assert_told(&rig.told, 1, &the_rest, policy, ACTION_LOGIND);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_authorization_nothing_is_written() {
    let rig = rig("denied", Err(AuthError::NotAuthorized)).await;

    let refused = write_logind(&rig.client, &suspend_on_lid(), true).await;

    assert!(refused.is_err());
    assert!(fs::read_to_string(&rig.file).unwrap().starts_with("old"));
}

/// The file as it is before `sysdeck-grant enable logindd`, root's alone, or not there at all: the
/// answer has a name of its own, which the panel knows.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_was_not_given_to_the_service_is_said_by_the_name_of_the_error() {
    use std::os::unix::fs::PermissionsExt;
    let rig = rig("ungranted", Ok(())).await;
    fs::set_permissions(&rig.file, fs::Permissions::from_mode(0o444)).unwrap();
    let refused = write_logind(&rig.client, &suspend_on_lid(), true)
        .await
        .unwrap_err();
    assert!(grant::LOGIND.is_refusal(&refused), "{refused:?}");
    assert!(refused.to_string().contains("sysdeck-grant enable logindd"));
    assert!(fs::read_to_string(&rig.file).unwrap().starts_with("old"));

    fs::remove_file(&rig.file).unwrap();
    let missing = write_logind(&rig.client, &suspend_on_lid(), true)
        .await
        .unwrap_err();
    assert!(grant::LOGIND.is_refusal(&missing), "{missing:?}");
    assert!(!rig.file.exists(), "the service makes no file");
}

#[test]
fn the_unit_the_file_and_the_action_match_the_code() {
    let unit = include_str!("../../../packaging/systemd/sysdeck-logindd.service.in");
    for line in [
        format!("User={LOGIND_USER}"),
        "CapabilityBoundingSet=".to_owned(),
        format!("ReadWritePaths={FILE_PATH}"),
    ] {
        assert!(unit.lines().any(|l| l == line), "{line}");
    }
    // The file is made at install for root alone, so that the unit starts, and it is the grant
    // that gives it to the service.
    let made = include_str!("../../../packaging/tmpfiles.conf");
    assert!(made.lines().any(|l| l == format!("f {FILE_PATH} - - - -")));
    let rules = || made.lines().filter(|l| !l.starts_with('#'));
    assert!(
        rules().all(|l| !l.contains(LOGIND_USER)),
        "given at install"
    );
    let given = include_str!("../../../packaging/grants/logindd.conf");
    let rule = format!("z {FILE_PATH} 0664 root {LOGIND_USER} -");
    assert!(given.lines().any(|l| l == rule), "{rule}");
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    let declared = policy
        .split(&format!("<action id=\"{ACTION_LOGIND}\">"))
        .nth(1)
        .and_then(|rest| rest.split("</action>").next())
        .expect("declared");
    assert!(declared.contains(&format!("unix-user:{LOGIND_USER}")));
}
