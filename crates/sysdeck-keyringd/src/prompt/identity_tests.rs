//! Who is asked "may this program?": only the connection that is told to be the installed
//! prompter, and by its own name on the bus.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sysdeck_core::keyring::prompt::{NAME as PROMPTER, PATH as PROMPTER_PATH};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, OwnedFd, interface};

use super::*;

type Asked = Arc<Mutex<Vec<String>>>;

/// A box that always says `always`, and writes down that it was asked.
struct Box1 {
    asked: Asked,
}

#[interface(name = "org.sysdeck.KeyringPrompt1")]
impl Box1 {
    fn ask(&self, kind: String, _details: HashMap<String, String>) -> (bool, OwnedFd) {
        self.asked.lock().unwrap().push(kind);
        (true, pipe::give("always").unwrap().into())
    }
}

/// A connection that serves the box, with or without the name of the prompter.
async fn a_box(bus: &PrivateBus, named: bool) -> (Connection, Asked) {
    let asked = Asked::default();
    let connection = bus.connect().await;
    let served = Box1 {
        asked: asked.clone(),
    };
    connection
        .object_server()
        .at(PROMPTER_PATH, served)
        .await
        .unwrap();
    if named {
        connection.request_name(PROMPTER).await.unwrap();
    }
    (connection, asked)
}

/// Says yes or no, and writes down which connection it was asked about.
struct Told {
    yes: bool,
    about: Asked,
}

impl Identity for Told {
    fn is_the_prompter(&self, owner: &str) -> BoxFuture<'_, bool> {
        self.about.lock().unwrap().push(owner.to_owned());
        Box::pin(async move { self.yes })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompter_that_is_not_the_installed_one_is_never_asked() {
    let bus = PrivateBus::start();
    let (impostor, asked) = a_box(&bus, true).await;
    let about = Asked::default();
    let identity = Arc::new(Told {
        yes: false,
        about: about.clone(),
    });
    let prompter = OnTheBus::telling(bus.connect().await, identity);

    assert!(prompter.allow("/bin/x", Action::Read).await.is_err());

    assert!(asked.lock().unwrap().is_empty());
    let owner = impostor.unique_name().unwrap().to_string();
    assert_eq!(*about.lock().unwrap(), [owner]);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_an_identity_the_question_is_not_asked_of_anyone() {
    let bus = PrivateBus::start();
    let (_box, asked) = a_box(&bus, true).await;
    let prompter = OnTheBus::new(bus.connect().await);

    assert!(prompter.allow("/bin/x", Action::Read).await.is_err());

    assert!(asked.lock().unwrap().is_empty());
}

/// The box that is asked for the password is the box the user types it into: one that is not the
/// installed prompter is not asked, to open the vault or to make it (audit of 2026-12-30, S-05).
#[tokio::test(flavor = "multi_thread")]
async fn a_password_is_asked_only_of_the_installed_prompter() {
    let bus = PrivateBus::start();
    let (_impostor, asked) = a_box(&bus, true).await;
    for kind in [Kind::Unlock, Kind::Create] {
        let untold = OnTheBus::new(bus.connect().await);
        assert!(untold.ask(kind, None, false).await.is_err());
        let identity = Arc::new(Told {
            yes: false,
            about: Asked::default(),
        });
        let other = OnTheBus::telling(bus.connect().await, identity);
        assert!(other.ask(kind, None, false).await.is_err());
    }
    assert!(
        asked.lock().unwrap().is_empty(),
        "{:?}",
        asked.lock().unwrap()
    );

    let identity = Arc::new(Told {
        yes: true,
        about: Asked::default(),
    });
    let told = OnTheBus::telling(bus.connect().await, identity);
    let typed = told.ask(Kind::Unlock, None, false).await.unwrap();
    assert_eq!(typed.unwrap().as_str(), "always");
    assert_eq!(*asked.lock().unwrap(), ["unlock"]);
    assert!(Nobody.ask(Kind::Unlock, None, false).await.is_err());
}

/// Says yes of the real prompter and, before it answers, has the name change hands: the real one
/// lets go of it and an impostor takes it.
struct Swapped {
    real: Connection,
    impostor: Connection,
}

impl Identity for Swapped {
    fn is_the_prompter(&self, owner: &str) -> BoxFuture<'_, bool> {
        let is_real = self
            .real
            .unique_name()
            .is_some_and(|name| name.as_str() == owner);
        Box::pin(async move {
            self.real.release_name(PROMPTER).await.unwrap();
            self.impostor.request_name(PROMPTER).await.unwrap();
            is_real
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_one_that_was_told_is_the_one_that_is_asked_even_if_the_name_changes_hands() {
    let bus = PrivateBus::start();
    let (real, asked_real) = a_box(&bus, true).await;
    let (impostor, asked_impostor) = a_box(&bus, false).await;
    let identity = Arc::new(Swapped { real, impostor });
    let prompter = OnTheBus::telling(bus.connect().await, identity);

    let said = prompter.allow("/bin/x", Action::Read).await;

    assert_eq!(said.unwrap(), Some(Verdict::Always));
    assert_eq!(*asked_real.lock().unwrap(), ["allow"]);
    assert!(asked_impostor.lock().unwrap().is_empty());
}

/// Says yes the first time it is asked and no ever after, as a program that has since made its
/// memory private; and counts.
#[derive(Default)]
struct OnceOnly(Mutex<u32>);

impl Identity for OnceOnly {
    fn is_the_prompter(&self, _: &str) -> BoxFuture<'_, bool> {
        let mut asked = self.0.lock().unwrap();
        *asked += 1;
        let first = *asked == 1;
        Box::pin(async move { first })
    }
}

#[tokio::test]
async fn a_connection_that_was_told_once_is_remembered_and_another_is_not() {
    let remembered = Remembered::new(OnceOnly::default());
    assert!(remembered.is_the_prompter(":1.7").await);
    assert!(remembered.is_the_prompter(":1.7").await);
    assert_eq!(*remembered.inner.0.lock().unwrap(), 1, "not asked again");
    assert!(!remembered.is_the_prompter(":1.8").await);
    assert!(!remembered.is_the_prompter(":1.8").await);
    assert_eq!(*remembered.inner.0.lock().unwrap(), 3, "a no is not kept");
}

/// Says yes to everyone, and counts.
#[derive(Default)]
struct Counting(Mutex<u32>);

impl Identity for Counting {
    fn is_the_prompter(&self, _: &str) -> BoxFuture<'_, bool> {
        *self.0.lock().unwrap() += 1;
        Box::pin(async { true })
    }
}

#[tokio::test]
async fn a_second_connection_does_not_make_the_first_be_forgotten() {
    let remembered = Remembered::new(Counting::default());
    assert!(remembered.is_the_prompter(":1.7").await);
    assert!(remembered.is_the_prompter(":1.8").await);
    assert!(remembered.is_the_prompter(":1.7").await);
    assert_eq!(*remembered.inner.0.lock().unwrap(), 2);
}

#[tokio::test]
async fn no_more_connections_than_the_bound_are_remembered() {
    let remembered = Remembered::new(Says(true));
    for n in 0..=MOST_REMEMBERED {
        assert!(remembered.is_the_prompter(&format!(":1.{n}")).await);
    }
    assert!(remembered.proven.lock().unwrap().len() <= MOST_REMEMBERED);
}

struct Says(bool);

impl Identity for Says {
    fn is_the_prompter(&self, _: &str) -> BoxFuture<'_, bool> {
        Box::pin(async move { self.0 })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn at_the_desk_only_the_prompter_is_told_yes_and_it_is_asked_about_the_caller() {
    use sysdeck_core::keyring::{NAME, PATH, PrompterDeskProxy};
    for yes in [true, false] {
        let bus = PrivateBus::start();
        let about = Asked::default();
        let identity = Arc::new(Told {
            yes,
            about: about.clone(),
        });
        let keyring = bus.connect().await;
        keyring
            .object_server()
            .at(PATH, Desk::new(identity))
            .await
            .unwrap();
        keyring.request_name(NAME).await.unwrap();
        let caller = bus.connect().await;
        let desk = PrompterDeskProxy::new(&caller).await.unwrap();

        assert_eq!(desk.here().await.is_ok(), yes);

        let own = caller.unique_name().unwrap().to_string();
        assert_eq!(*about.lock().unwrap(), [own]);
    }
}
