//! Integration test: `sysdeck-core`'s client against `GpuService` on a private bus, with a
//! scripted authorizer, a fake card and a journal the test reads back.

mod common;

use std::sync::{Arc, Mutex};

use common::{Lines, fdo_error, kind, serve};
use sysdeck_authz::{
    AuthError,
    testing::{AllowAll, Scripted, assert_told},
};
use sysdeck_core::{
    daemon::{reset_gpu_power_cap, set_gpu_power_cap},
    gpu_power::Card,
    wire::{ACTION_GPU_POWER_CAP, GPU_NAME, GPU_PATH},
};
use sysdeck_gpud::hardware::Hardware;
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

const CARD: &str = "0000:03:00.0";

type Writes = Arc<Mutex<Vec<(String, u32)>>>;

struct Fake {
    default: Option<u32>,
    writes: Writes,
}

impl Hardware for Fake {
    fn card(&self, id: &str) -> Option<Card> {
        (id == CARD).then(|| Card {
            id: id.to_owned(),
            hwmon: "hwmon7".into(),
            current: Some(200),
            min: 100,
            max: 250,
            default: self.default,
        })
    }

    fn write(&self, id: &str, watts: u32) -> Result<(), String> {
        self.writes.lock().unwrap().push((id.to_owned(), watts));
        Ok(())
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    writes: Writes,
    lines: Lines,
}

impl Rig {
    async fn start<A>(authorizer: A, default: Option<u32>) -> Self
    where
        A: sysdeck_authz::Authorizer + Send + Sync + 'static,
    {
        let writes = Writes::default();
        let bus = PrivateBus::start();
        let fake = Fake {
            default,
            writes: writes.clone(),
        };
        let (server, lines) = serve(&bus, fake, authorizer).await;
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            writes,
            lines,
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_authorized_request_limits_the_card_and_is_written_to_the_journal() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start(authorizer, Some(220)).await;
    set_gpu_power_cap(&rig.client, CARD, 150, false)
        .await
        .unwrap();
    assert_told(
        &told,
        0,
        &[("card", CARD), ("watts", "150")],
        include_str!("../../../data/polkit/org.sysdeck.policy"),
        ACTION_GPU_POWER_CAP,
    );
    assert_eq!(*rig.writes.lock().unwrap(), [(CARD.to_owned(), 150)]);
    assert!(format!("{:?}", asked.lock().unwrap()).contains(ACTION_GPU_POWER_CAP));
    assert!(rig.lines.lock().unwrap()[0].contains("card 0000:03:00.0 limited to 150 W"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_polkit_reaches_the_client_and_the_card_is_not_touched() {
    for (refusal, expected) in [
        (AuthError::NotAuthorized, "AccessDenied"),
        (
            AuthError::AuthenticationRequired,
            "InteractiveAuthorizationRequired",
        ),
        (AuthError::Failed("no polkit".into()), "Failed"),
    ] {
        let rig = Rig::start(Scripted::new(Err(refusal)), Some(220)).await;
        let error = fdo_error(
            set_gpu_power_cap(&rig.client, CARD, 150, false)
                .await
                .unwrap_err(),
        );
        assert_eq!(kind(&error), expected);
        assert!(rig.writes.lock().unwrap().is_empty(), "{expected}");
        assert!(rig.lines.lock().unwrap()[0].contains("refused"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_or_a_limit_that_is_not_possible_is_refused_before_polkit_is_asked() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Some(220)).await;
    for (card, watts, expected) in [
        ("../etc/x", 150, "InvalidArgs"),
        ("", 150, "InvalidArgs"),
        (CARD, 0, "InvalidArgs"),
        (CARD, 99, "InvalidArgs"),
        (CARD, 251, "InvalidArgs"),
        (CARD, u32::MAX, "InvalidArgs"),
        ("0000:09:00.0", 150, "NotSupported"),
    ] {
        let reply = rig
            .client
            .call_method(
                Some(GPU_NAME),
                GPU_PATH,
                Some("org.sysdeck.Gpu1"),
                "SetPowerCap",
                &(card, watts, false),
            )
            .await;
        assert_eq!(
            kind(&fdo_error(reply.unwrap_err())),
            expected,
            "{card:?} {watts}"
        );
    }
    assert!(asked.lock().unwrap().is_empty(), "polkit was not asked");
    assert!(rig.writes.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn giving_the_default_back_needs_no_password() {
    let authorizer = Scripted::new(Err(AuthError::NotAuthorized));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Some(220)).await;
    reset_gpu_power_cap(&rig.client, CARD).await.unwrap();
    assert_eq!(*rig.writes.lock().unwrap(), [(CARD.to_owned(), 220)]);
    assert!(asked.lock().unwrap().is_empty());
    let error = fdo_error(reset_gpu_power_cap(&rig.client, "../x").await.unwrap_err());
    assert_eq!(kind(&error), "InvalidArgs");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_with_no_default_cannot_be_given_one() {
    let rig = Rig::start(AllowAll, None).await;
    let error = fdo_error(reset_gpu_power_cap(&rig.client, CARD).await.unwrap_err());
    assert_eq!(kind(&error), "NotSupported");
    assert!(rig.writes.lock().unwrap().is_empty());
}
