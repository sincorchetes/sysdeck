//! Integration test: the agent of a whole session, as a desktop registers it.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_auth::{AGENT_PATH, RegisterError, SystemHelper, serve_session};
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedVariant, fdo, interface};

/// The kind of the subject, the session it names, the locale and the path.
type Calls = Arc<Mutex<Vec<(String, String, String, String)>>>;

struct FakePolkit(Calls);

#[interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl FakePolkit {
    fn register_authentication_agent(
        &self,
        subject: (String, HashMap<String, OwnedVariant>),
        locale: String,
        object_path: String,
    ) -> fdo::Result<()> {
        let (kind, details) = subject;
        let session = details
            .get("session-id")
            .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
            .unwrap_or_default();
        let taken = session == "taken";
        self.0
            .lock()
            .unwrap()
            .push((kind, session, locale, object_path));
        if taken {
            return Err(fdo::Error::Failed(
                "An authentication agent already exists for the given subject".into(),
            ));
        }
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_is_registered_for_the_session_it_is_given() {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let polkit = bus.connect().await;
    let path = "/org/freedesktop/PolicyKit1/Authority";
    let fake = FakePolkit(calls.clone());
    polkit.object_server().at(path, fake).await.unwrap();
    polkit
        .request_name("org.freedesktop.PolicyKit1")
        .await
        .unwrap();

    let agent = bus.connect().await;
    let served = serve_session(&agent, SystemHelper::default(), "es_ES.UTF-8", "7").await;
    assert!(served.is_ok());
    let second = bus.connect().await;
    let refused = serve_session(&second, SystemHelper::default(), "en_US.UTF-8", "taken").await;
    assert!(matches!(refused, Err(RegisterError::AlreadyRegistered(_))));

    let calls = calls.lock().unwrap();
    let expected = |session: &str, locale: &str| {
        (
            "unix-session".to_owned(),
            session.to_owned(),
            locale.to_owned(),
            AGENT_PATH.to_owned(),
        )
    };
    assert_eq!(
        *calls,
        [
            expected("7", "es_ES.UTF-8"),
            expected("taken", "en_US.UTF-8")
        ]
    );
}
