//! Integration test: `sysdeck-core`'s client against `FanService` on a private bus, with a
//! scripted authorizer, a fake machine and a journal the test reads back.

mod common;

use std::sync::{Arc, Mutex};

use common::{Lines, fdo_error, kind, serve};
use sysdeck_authz::{
    AuthError,
    testing::{AllowAll, Scripted, assert_told},
};
use sysdeck_core::{
    daemon::{release_fan, set_fan_speed},
    fan::{Control, Fan},
    wire::{ACTION_FANS_CONTROL, FANS_NAME, FANS_PATH},
};
use sysdeck_fand::{hardware::Hardware, holds::Holds};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

type Calls = Arc<Mutex<Vec<(String, Control)>>>;

struct Fake {
    hot: Option<f64>,
    calls: Calls,
}

impl Hardware for Fake {
    fn fans(&self) -> Vec<Fan> {
        vec![]
    }

    fn hottest(&self) -> Option<f64> {
        self.hot
    }

    fn apply(&self, fan: &str, control: Control) -> Result<(), String> {
        self.calls.lock().unwrap().push((fan.to_owned(), control));
        Ok(())
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    calls: Calls,
    lines: Lines,
}

impl Rig {
    async fn start<A>(authorizer: A, hot: Option<f64>) -> Self
    where
        A: sysdeck_authz::Authorizer + Send + Sync + 'static,
    {
        let calls = Calls::default();
        let bus = PrivateBus::start();
        let holds = Arc::new(Holds::new(Fake {
            hot,
            calls: calls.clone(),
        }));
        let (server, lines) = serve(&bus, holds, authorizer).await;
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            calls,
            lines,
        }
    }
}

const FAN: &str = "nct6775:nct6775.656:1";

#[tokio::test(flavor = "multi_thread")]
async fn an_authorized_request_holds_the_fan_and_is_written_to_the_journal() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start(authorizer, Some(50.0)).await;
    set_fan_speed(&rig.client, FAN, 60, false).await.unwrap();
    assert_told(
        &told,
        0,
        &[("fan", FAN), ("percent", "60")],
        include_str!("../../../data/polkit/org.sysdeck.policy"),
        ACTION_FANS_CONTROL,
    );
    assert_eq!(
        *rig.calls.lock().unwrap(),
        [(FAN.to_owned(), Control::Manual(60))]
    );
    let asked = asked.lock().unwrap().clone();
    assert!(
        format!("{asked:?}").contains(ACTION_FANS_CONTROL),
        "{asked:?}"
    );
    assert!(rig.lines.lock().unwrap()[0].contains("fan nct6775:nct6775.656:1 to 60%"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_polkit_reaches_the_client_and_the_fan_is_not_touched() {
    for (refusal, expected) in [
        (AuthError::NotAuthorized, "AccessDenied"),
        (
            AuthError::AuthenticationRequired,
            "InteractiveAuthorizationRequired",
        ),
        (AuthError::Failed("no polkit".into()), "Failed"),
    ] {
        let rig = Rig::start(Scripted::new(Err(refusal)), None).await;
        let error = fdo_error(
            set_fan_speed(&rig.client, FAN, 60, false)
                .await
                .unwrap_err(),
        );
        assert_eq!(kind(&error), expected);
        assert!(rig.calls.lock().unwrap().is_empty(), "{expected}");
        assert!(rig.lines.lock().unwrap()[0].contains("refused"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_or_a_speed_that_is_not_possible_is_refused_before_polkit_is_asked() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, None).await;
    for (fan, percent) in [
        ("../etc/x", 50),
        ("", 50),
        ("a b", 50),
        (FAN, 0),
        (FAN, 24),
        (FAN, 101),
        (FAN, 4_000_000_000_u32),
    ] {
        let reply = rig
            .client
            .call_method(
                Some(FANS_NAME),
                FANS_PATH,
                Some("org.sysdeck.Fans1"),
                "SetSpeed",
                &(fan, percent, false),
            )
            .await;
        let error = fdo_error(reply.unwrap_err());
        assert_eq!(kind(&error), "InvalidArgs", "{fan:?} {percent}");
    }
    assert!(asked.lock().unwrap().is_empty(), "polkit was not asked");
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hot_machine_is_not_supported_and_the_fan_is_not_held() {
    let rig = Rig::start(AllowAll, Some(90.0)).await;
    let error = fdo_error(
        set_fan_speed(&rig.client, FAN, 60, false)
            .await
            .unwrap_err(),
    );
    assert_eq!(kind(&error), "NotSupported");
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn giving_a_fan_back_needs_no_password_and_works_even_when_hot() {
    let authorizer = Scripted::new(Err(AuthError::NotAuthorized));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Some(120.0)).await;
    release_fan(&rig.client, FAN).await.unwrap();
    assert_eq!(
        *rig.calls.lock().unwrap(),
        [(FAN.to_owned(), Control::Automatic)]
    );
    assert!(asked.lock().unwrap().is_empty());
    let error = fdo_error(release_fan(&rig.client, "../x").await.unwrap_err());
    assert_eq!(kind(&error), "InvalidArgs");
}
