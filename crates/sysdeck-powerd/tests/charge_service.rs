//! Integration test: how the battery is charged, asked of `PowerService` on a private bus with a
//! scripted authorizer, a fake applier and a journal the test reads back.

mod common;

use std::sync::{Arc, Mutex};

use common::{Lines, fdo_error, kind, serve};
use sysdeck_authz::{
    AuthError,
    testing::{AllowAll, Scripted, assert_told},
};
use sysdeck_core::{
    battery_charge::Mode,
    daemon::set_charge_mode,
    power_profile::{Profile, Refusal},
    power_saving::Saving,
    wire::{ACTION_POWER_CHARGE, POWER_NAME, POWER_PATH},
};
use sysdeck_powerd::applier::{Applier, ApplyError};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

type Modes = Arc<Mutex<Vec<Mode>>>;

/// An applier that changes nothing: it records the charge modes it is asked for.
struct Fake {
    result: Result<usize, ApplyError>,
    modes: Modes,
}

impl Applier for Fake {
    fn apply(&self, _: Profile) -> Result<usize, ApplyError> {
        unreachable!("a profile is not asked here")
    }

    fn set_saving(&self, _: Saving, _: bool) -> Result<usize, ApplyError> {
        unreachable!("a saving is not asked here")
    }

    fn set_charge(&self, mode: Mode) -> Result<usize, ApplyError> {
        self.modes.lock().unwrap().push(mode);
        self.result.clone()
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    modes: Modes,
    lines: Lines,
}

impl Rig {
    async fn start<A>(authorizer: A, result: Result<usize, ApplyError>) -> Self
    where
        A: sysdeck_authz::Authorizer + Send + Sync + 'static,
    {
        let modes = Modes::default();
        let bus = PrivateBus::start();
        let fake = Fake {
            result,
            modes: modes.clone(),
        };
        let (server, lines) = serve(&bus, fake, authorizer).await;
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            modes,
            lines,
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mode_is_set_by_its_name_after_polkit_and_is_written_to_the_journal() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start(authorizer, Ok(2)).await;
    set_charge_mode(&rig.client, Mode::Limit80, false)
        .await
        .unwrap();
    assert_told(
        &told,
        0,
        &[("mode", Mode::Limit80.key())],
        include_str!("../../../data/polkit/org.sysdeck.policy"),
        ACTION_POWER_CHARGE,
    );
    assert_eq!(*rig.modes.lock().unwrap(), [Mode::Limit80]);
    let asked = asked.lock().unwrap().clone();
    assert!(
        format!("{:?}", asked[0]).contains(ACTION_POWER_CHARGE),
        "{asked:?}"
    );
    let lines = rig.lines.lock().unwrap().clone();
    assert!(lines[0].contains("battery charge limit-80"), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_mode_of_the_list_is_set_by_its_own_name() {
    let rig = Rig::start(AllowAll, Ok(1)).await;
    for mode in Mode::ALL {
        set_charge_mode(&rig.client, mode, false).await.unwrap();
    }
    assert_eq!(*rig.modes.lock().unwrap(), Mode::ALL);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_not_a_mode_is_refused_before_polkit_is_asked() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Ok(1)).await;
    for bad in ["80", "", "force-discharge", "../../x", "bypass\n", "Full"] {
        let reply = rig
            .client
            .call_method(
                Some(POWER_NAME),
                POWER_PATH,
                Some("org.sysdeck.Power1"),
                "SetCharge",
                &(bad, false),
            )
            .await;
        let error = fdo_error(reply.unwrap_err());
        assert_eq!(kind(&error), "InvalidArgs", "{bad:?}");
    }
    assert!(asked.lock().unwrap().is_empty(), "polkit was not asked");
    assert!(rig.modes.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_polkit_changes_nothing() {
    let rig = Rig::start(Scripted::new(Err(AuthError::NotAuthorized)), Ok(1)).await;
    let error = fdo_error(
        set_charge_mode(&rig.client, Mode::Bypass, false)
            .await
            .unwrap_err(),
    );
    assert_eq!(kind(&error), "AccessDenied");
    assert!(rig.modes.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_cannot_do_it_is_not_supported_and_a_failed_write_is_told() {
    let rig = Rig::start(AllowAll, Err(ApplyError::Refused(Refusal::NothingToSet))).await;
    let error = fdo_error(
        set_charge_mode(&rig.client, Mode::Limit80, false)
            .await
            .unwrap_err(),
    );
    assert_eq!(kind(&error), "NotSupported");
    let rig = Rig::start(AllowAll, Err(ApplyError::Failed("1 not written".into()))).await;
    let error = fdo_error(
        set_charge_mode(&rig.client, Mode::Full, false)
            .await
            .unwrap_err(),
    );
    assert_eq!(kind(&error), "Failed");
}
