//! The `allow` question over the bus, with a prompter that answers as the user would.

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};

use sysdeck_core::keyring::prompt::{NAME as PROMPTER, PATH as PROMPTER_PATH};
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedFd, interface};

use super::*;

type Asked = Arc<Mutex<Vec<(String, HashMap<String, String>)>>>;

/// What the box says back, in order: `(answered, text)`.
struct User {
    answers: Mutex<VecDeque<(bool, &'static str)>>,
    asked: Asked,
}

#[interface(name = "org.sysdeck.KeyringPrompt1")]
impl User {
    fn ask(&self, kind: String, details: HashMap<String, String>) -> (bool, OwnedFd) {
        self.asked.lock().unwrap().push((kind, details));
        let (answered, text) = self
            .answers
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or((false, ""));
        (answered, pipe::give(text).unwrap().into())
    }
}

async fn on_the_bus(
    answers: Vec<(bool, &'static str)>,
) -> (PrivateBus, zbus::Connection, OnTheBus, Asked) {
    let bus = PrivateBus::start();
    let asked = Asked::default();
    let prompter = bus.connect().await;
    let user = User {
        answers: Mutex::new(answers.into()),
        asked: asked.clone(),
    };
    prompter
        .object_server()
        .at(PROMPTER_PATH, user)
        .await
        .unwrap();
    prompter.request_name(PROMPTER).await.unwrap();
    let client = bus.connect().await;
    let told = OnTheBus::telling(client, Arc::new(Says(true)));
    (bus, prompter, told, asked)
}

/// An identity that says the same of whoever holds the name.
struct Says(bool);

impl Identity for Says {
    fn is_the_prompter(&self, _: &str) -> BoxFuture<'_, bool> {
        Box::pin(async move { self.0 })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_program_and_what_it_wants_are_asked_and_the_answer_is_read() {
    for (word, verdict) in [
        ("once", Verdict::Once),
        ("always", Verdict::Always),
        ("never", Verdict::Never),
    ] {
        let (_bus, _user, prompter, asked) = on_the_bus(vec![(true, word)]).await;
        let said = prompter.allow("/usr/bin/secret-tool", Action::Write).await;
        assert_eq!(said.unwrap(), Some(verdict));
        let asked = asked.lock().unwrap();
        assert_eq!(asked[0].0, "allow");
        assert_eq!(asked[0].1["program"], "/usr/bin/secret-tool");
        assert_eq!(asked[0].1["action"], "write");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_box_is_no_answer() {
    let (_bus, _user, prompter, _) = on_the_bus(vec![(false, "")]).await;
    assert_eq!(prompter.allow("/bin/x", Action::Read).await.unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_not_one_is_a_prompter_that_cannot_be_trusted() {
    let (_bus, _user, prompter, _) = on_the_bus(vec![(true, "perhaps")]).await;
    assert!(prompter.allow("/bin/x", Action::Read).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_prompter_the_answer_is_unreachable() {
    let bus = PrivateBus::start();
    let prompter = OnTheBus::telling(bus.connect().await, Arc::new(Says(true)));
    assert!(prompter.allow("/bin/x", Action::Read).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompter_that_does_not_ask_is_a_no_by_default() {
    struct Deaf;
    impl Prompter for Deaf {
        fn ask(
            &self,
            _: Kind,
            _: Option<u32>,
            _: bool,
        ) -> BoxFuture<'_, Result<Option<Zeroizing<String>>, Unreachable>> {
            Box::pin(async { Ok(None) })
        }
    }
    assert!(Deaf.allow("/bin/x", Action::Read).await.is_err());
    assert!(Deaf.new_login().await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_new_password_of_the_login_is_asked_of_the_told_prompter_and_read() {
    let (_bus, _user, prompter, asked) = on_the_bus(vec![(true, "new one"), (false, "")]).await;
    let typed = prompter.new_login().await.unwrap();
    assert_eq!(typed.as_deref().map(String::as_str), Some("new one"));
    assert_eq!(asked.lock().unwrap()[0].0, "login");
    assert!(asked.lock().unwrap()[0].1.is_empty());
    assert_eq!(prompter.new_login().await.unwrap(), None, "a closed box");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_prompter_that_is_not_told_or_not_the_installed_one_is_never_asked_for_it() {
    let (bus, _user, _, asked) = on_the_bus(vec![(true, "planted")]).await;
    let untold = OnTheBus::new(bus.connect().await);
    assert!(untold.new_login().await.is_err());
    let other = OnTheBus::telling(bus.connect().await, Arc::new(Says(false)));
    assert!(other.new_login().await.is_err());
    assert!(asked.lock().unwrap().is_empty());
}
