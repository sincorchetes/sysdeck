//! Integration test: `sysdeck-core`'s client against `PowerService` on a private bus, with a
//! scripted authorizer, a fake applier and a journal the test reads back.

mod common;

use std::sync::{Arc, Mutex};

use common::{Lines, fdo_error, kind, serve};
use sysdeck_authz::{
    AuthError,
    testing::{AllowAll, Scripted, assert_told},
};
use sysdeck_core::{
    daemon::{apply_power_profile, set_power_saving},
    power_profile::{Profile, Refusal},
    power_saving::Saving,
    wire::{ACTION_POWER_APPLY, ACTION_POWER_SAVING, POWER_NAME, POWER_PATH},
};
use sysdeck_powerd::applier::{Applier, ApplyError};
use sysdeck_testutil::PrivateBus;
use zbus::Connection;

const POLICY: &str = include_str!("../../../data/polkit/org.sysdeck.policy");

type Calls = Arc<Mutex<Vec<Profile>>>;
type Savings = Arc<Mutex<Vec<(Saving, bool)>>>;

/// An applier that changes nothing: it records what it is asked and answers `result`.
struct Fake {
    result: Result<usize, ApplyError>,
    calls: Calls,
    savings: Savings,
}

impl Applier for Fake {
    fn apply(&self, profile: Profile) -> Result<usize, ApplyError> {
        self.calls.lock().unwrap().push(profile);
        self.result.clone()
    }

    fn set_saving(&self, saving: Saving, on: bool) -> Result<usize, ApplyError> {
        self.savings.lock().unwrap().push((saving, on));
        self.result.clone()
    }

    fn set_charge(&self, _: sysdeck_core::battery_charge::Mode) -> Result<usize, ApplyError> {
        unreachable!("the charge is not asked here")
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    calls: Calls,
    savings: Savings,
    lines: Lines,
}

impl Rig {
    async fn start<A>(authorizer: A, result: Result<usize, ApplyError>) -> Self
    where
        A: sysdeck_authz::Authorizer + Send + Sync + 'static,
    {
        let calls = Calls::default();
        let savings = Savings::default();
        let bus = PrivateBus::start();
        let (server, lines) = serve(
            &bus,
            Fake {
                result,
                calls: calls.clone(),
                savings: savings.clone(),
            },
            authorizer,
        )
        .await;
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            calls,
            savings,
            lines,
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_authorized_request_applies_the_profile_and_is_written_to_the_journal() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start(authorizer, Ok(6)).await;
    apply_power_profile(&rig.client, Profile::Balanced, false)
        .await
        .unwrap();
    assert_told(
        &told,
        0,
        &[("profile", Profile::Balanced.key())],
        POLICY,
        ACTION_POWER_APPLY,
    );
    assert_eq!(*rig.calls.lock().unwrap(), [Profile::Balanced]);
    let asked = asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert!(
        format!("{:?}", asked[0]).contains(ACTION_POWER_APPLY),
        "{asked:?}"
    );
    let lines = rig.lines.lock().unwrap().clone();
    assert!(lines[0].contains("power profile balanced"), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_profile_of_the_list_is_applied_by_its_own_name() {
    let rig = Rig::start(AllowAll, Ok(1)).await;
    for profile in Profile::ALL {
        apply_power_profile(&rig.client, profile, false)
            .await
            .unwrap();
    }
    assert_eq!(*rig.calls.lock().unwrap(), Profile::ALL);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_polkit_reaches_the_client_and_nothing_is_changed() {
    for (refusal, expected) in [
        (AuthError::NotAuthorized, "AccessDenied"),
        (
            AuthError::AuthenticationRequired,
            "InteractiveAuthorizationRequired",
        ),
        (AuthError::Failed("no polkit".into()), "Failed"),
    ] {
        let rig = Rig::start(Scripted::new(Err(refusal)), Ok(1)).await;
        let error = fdo_error(
            apply_power_profile(&rig.client, Profile::PowerSave, false)
                .await
                .unwrap_err(),
        );
        assert_eq!(kind(&error), expected);
        assert!(
            rig.calls.lock().unwrap().is_empty(),
            "{expected}: it applied"
        );
        assert!(rig.lines.lock().unwrap()[0].contains("refused"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_not_a_profile_is_refused_before_polkit_is_asked() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Ok(1)).await;
    for bad in ["turbo", "", "Balanced", "../../etc", "balanced\n"] {
        let reply = rig
            .client
            .call_method(
                Some(POWER_NAME),
                POWER_PATH,
                Some("org.sysdeck.Power1"),
                "ApplyProfile",
                &(bad, false),
            )
            .await;
        let error = fdo_error(reply.unwrap_err());
        assert_eq!(kind(&error), "InvalidArgs", "{bad:?}");
    }
    assert!(asked.lock().unwrap().is_empty(), "polkit was not asked");
    assert!(rig.calls.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_machine_will_not_take_is_not_supported_and_a_failed_write_is_told() {
    let rig = Rig::start(AllowAll, Err(ApplyError::Refused(Refusal::NeedsMains))).await;
    let error = fdo_error(
        apply_power_profile(&rig.client, Profile::FullPerformance, false)
            .await
            .unwrap_err(),
    );
    assert_eq!(kind(&error), "NotSupported");
    let rig = Rig::start(AllowAll, Err(ApplyError::Failed("2 not written".into()))).await;
    let error = fdo_error(
        apply_power_profile(&rig.client, Profile::Balanced, false)
            .await
            .unwrap_err(),
    );
    assert_eq!(kind(&error), "Failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saving_is_switched_by_its_name_after_polkit_and_is_written_to_the_journal() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let told = authorizer.told.clone();
    let rig = Rig::start(authorizer, Ok(2)).await;
    set_power_saving(&rig.client, Saving::UsbAutosuspend, true, false)
        .await
        .unwrap();
    set_power_saving(&rig.client, Saving::SataLinkPower, false, false)
        .await
        .unwrap();
    let usb = [("saving", Saving::UsbAutosuspend.key()), ("state", "on")];
    assert_told(&told, 0, &usb, POLICY, ACTION_POWER_SAVING);
    let sata = [("saving", Saving::SataLinkPower.key()), ("state", "off")];
    assert_told(&told, 1, &sata, POLICY, ACTION_POWER_SAVING);
    assert_eq!(
        *rig.savings.lock().unwrap(),
        [
            (Saving::UsbAutosuspend, true),
            (Saving::SataLinkPower, false)
        ]
    );
    let asked = asked.lock().unwrap().clone();
    assert!(
        format!("{:?}", asked[0]).contains(ACTION_POWER_SAVING),
        "{asked:?}"
    );
    let lines = rig.lines.lock().unwrap().clone();
    assert!(
        lines[0].contains("power saving usb-autosuspend on"),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_not_a_saving_is_refused_before_polkit_is_asked() {
    let authorizer = Scripted::new(Ok(()));
    let asked = authorizer.asked.clone();
    let rig = Rig::start(authorizer, Ok(1)).await;
    for bad in ["usb", "", "../../x", "usb-autosuspend\n", "balanced"] {
        let reply = rig
            .client
            .call_method(
                Some(POWER_NAME),
                POWER_PATH,
                Some("org.sysdeck.Power1"),
                "SetSaving",
                &(bad, true, false),
            )
            .await;
        assert_eq!(
            kind(&fdo_error(reply.unwrap_err())),
            "InvalidArgs",
            "{bad:?}"
        );
    }
    assert!(asked.lock().unwrap().is_empty(), "polkit was not asked");
    assert!(rig.savings.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_polkit_switches_nothing() {
    let rig = Rig::start(Scripted::new(Err(AuthError::NotAuthorized)), Ok(1)).await;
    let error = fdo_error(
        set_power_saving(&rig.client, Saving::UsbAutosuspend, true, false)
            .await
            .unwrap_err(),
    );
    assert_eq!(kind(&error), "AccessDenied");
    assert!(rig.savings.lock().unwrap().is_empty());
}
