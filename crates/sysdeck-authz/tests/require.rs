//! Integration test: `require` inside a D-Bus method, the way the services use it.

use std::sync::{Arc, Mutex};

use sysdeck_authz::{AuthError, Authorizer, require};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, fdo, interface, message::Header};

const NAME: &str = "org.example.Guarded";
const PATH: &str = "/org/example/Guarded";
const ACTION: &str = "org.example.act";

/// An authorizer with a fixed answer that remembers what it was asked.
struct Scripted {
    answer: Result<(), AuthError>,
    asked: Arc<Mutex<Vec<(String, String, bool)>>>,
}

impl Authorizer for Scripted {
    async fn check(&self, caller: &str, action: &str, interactive: bool) -> Result<(), AuthError> {
        self.asked
            .lock()
            .unwrap()
            .push((caller.into(), action.into(), interactive));
        self.answer.clone()
    }
}

/// A service with one method that does something only when it is authorized.
struct Guarded {
    authorizer: Scripted,
    done: Arc<Mutex<usize>>,
}

#[interface(name = "org.example.Guarded")]
impl Guarded {
    async fn go(&self, interactive: bool, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        require(&self.authorizer, &header, ACTION, interactive).await?;
        *self.done.lock().unwrap() += 1;
        Ok(())
    }
}

struct Rig {
    _bus: PrivateBus,
    _server: Connection,
    client: Connection,
    asked: Arc<Mutex<Vec<(String, String, bool)>>>,
    done: Arc<Mutex<usize>>,
}

impl Rig {
    async fn start(answer: Result<(), AuthError>) -> Self {
        let bus = PrivateBus::start();
        let asked = Arc::new(Mutex::new(vec![]));
        let done = Arc::new(Mutex::new(0));
        let guarded = Guarded {
            authorizer: Scripted {
                answer,
                asked: asked.clone(),
            },
            done: done.clone(),
        };
        let server = bus
            .builder()
            .name(NAME)
            .serve_at(PATH, guarded)
            .build()
            .await
            .unwrap();
        let client = bus.connect().await;
        Self {
            _bus: bus,
            _server: server,
            client,
            asked,
            done,
        }
    }

    async fn go(&self, interactive: bool) -> zbus::Result<()> {
        self.client
            .call_method(Some(NAME), PATH, Some(NAME), "Go", &(interactive,))
            .await
            .map(|_| ())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_authorized_call_goes_on_and_the_authorizer_hears_who_what_and_how() {
    let rig = Rig::start(Ok(())).await;

    rig.go(false).await.unwrap();
    rig.go(true).await.unwrap();

    let caller = rig.client.unique_name().unwrap().to_string();
    assert_eq!(
        *rig.asked.lock().unwrap(),
        [
            (caller.clone(), ACTION.to_owned(), false),
            (caller, ACTION.to_owned(), true)
        ]
    );
    assert_eq!(*rig.done.lock().unwrap(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_refusal_reaches_the_caller_as_its_dbus_error_and_the_method_does_not_run() {
    let cases = [
        (AuthError::NotAuthorized, "AccessDenied"),
        (
            AuthError::AuthenticationRequired,
            "InteractiveAuthorizationRequired",
        ),
        (AuthError::Failed("no polkit".into()), "Failed"),
    ];
    for (refusal, expected) in cases {
        let rig = Rig::start(Err(refusal)).await;

        let error = rig.go(false).await.unwrap_err();

        let zbus::Error::FDO(error) = error else {
            panic!("not a D-Bus error: {error:?}");
        };
        let got = match *error {
            fdo::Error::AccessDenied(_) => "AccessDenied",
            fdo::Error::InteractiveAuthorizationRequired(_) => "InteractiveAuthorizationRequired",
            fdo::Error::Failed(_) => "Failed",
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(got, expected);
        assert_eq!(*rig.done.lock().unwrap(), 0, "{expected}: the method ran");
    }
}
