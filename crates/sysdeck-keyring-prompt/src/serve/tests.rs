use std::{sync::Mutex, time::Duration};

use sysdeck_core::keyring::prompt::PrompterProxy;
use sysdeck_testutil::PrivateBus;
use tokio::time::timeout;
use zeroize::Zeroizing;

use super::*;

/// A screen that answers each question with what `answer` says; `None` closes the box.
async fn serving(
    answer: fn(&Question) -> Option<&'static str>,
) -> (PrivateBus, Connection, Connection) {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    serve(&server, move |question| {
        let typed = answer(&question).map(|text| Zeroizing::new(text.to_owned()));
        let _ = question.reply.send(typed);
        true
    })
    .await
    .unwrap();
    let client = the_keyring_on(&bus).await;
    (bus, server, client)
}

/// A connection that owns the name of the keyring, which is who may ask.
async fn the_keyring_on(bus: &PrivateBus) -> Connection {
    let keyring = bus.connect().await;
    keyring.request_name(keyring::NAME).await.unwrap();
    keyring
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_the_keyring_is_refused_and_sees_no_box() {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let shown = Arc::new(AtomicBool::new(false));
    let seen = shown.clone();
    serve(&server, move |question| {
        seen.store(true, Ordering::SeqCst);
        let _ = question.reply.send(Some(Zeroizing::new("secret".into())));
        true
    })
    .await
    .unwrap();
    let _keyring = the_keyring_on(&bus).await;
    let stranger = bus.connect().await;
    let prompter = PrompterProxy::new(&stranger).await.unwrap();
    let refused = prompter.ask("unlock", HashMap::new()).await.unwrap_err();
    assert!(
        matches!(&refused, zbus::Error::FDO(denied) if matches!(**denied, fdo::Error::AccessDenied(_))),
        "{refused}"
    );
    assert!(!shown.load(Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_keyring_on_the_bus_nobody_may_ask() {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    serve(&server, |_| true).await.unwrap();
    let stranger = bus.connect().await;
    let prompter = PrompterProxy::new(&stranger).await.unwrap();
    assert!(prompter.ask("unlock", HashMap::new()).await.is_err());
}

fn read(fd: OwnedFd) -> String {
    pipe::take(fd.into()).unwrap().as_str().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_user_types_comes_back_in_a_pipe() {
    let (_bus, _server, client) = serving(|_| Some("correct horse")).await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    let (answered, fd) = prompter.ask("unlock", HashMap::new()).await.unwrap();
    assert!(answered);
    assert_eq!(read(fd), "correct horse");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_box_is_not_an_answer() {
    let (_bus, _server, client) = serving(|_| None).await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    let (answered, fd) = prompter.ask("unlock", HashMap::new()).await.unwrap();
    assert!(!answered);
    assert_eq!(read(fd), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_kind_and_the_tries_left_reach_the_screen() {
    let (_bus, _server, client) = serving(|question| {
        let said = format!("{}:{:?}", question.kind.name(), question.attempts_left);
        Some(Box::leak(said.into_boxed_str()))
    })
    .await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    let details = HashMap::from([(detail::ATTEMPTS_LEFT.to_owned(), "3".to_owned())]);
    let (_, fd) = prompter.ask("create", details).await.unwrap();
    assert_eq!(read(fd), "create:Some(3)");
    let (_, fd) = prompter.ask("unlock", HashMap::new()).await.unwrap();
    assert_eq!(read(fd), "unlock:None");
}

#[tokio::test(flavor = "multi_thread")]
async fn tries_that_are_not_numbers_or_are_too_many_are_not_believed() {
    let (_bus, _server, client) = serving(|question| {
        let said = format!("{:?}", question.attempts_left);
        Some(Box::leak(said.into_boxed_str()))
    })
    .await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    for (sent, expected) in [("many", "None"), ("4000000000", "Some(99)"), ("-1", "None")] {
        let details = HashMap::from([(detail::ATTEMPTS_LEFT.to_owned(), sent.to_owned())]);
        let (_, fd) = prompter.ask("unlock", details).await.unwrap();
        assert_eq!(read(fd), expected, "{sent}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_that_is_not_one_is_refused() {
    let (_bus, _server, client) = serving(|_| Some("x")).await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    assert!(
        prompter
            .ask("format-the-disk", HashMap::new())
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_question_while_one_is_open_is_refused_and_the_first_is_not_lost() {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let waiting = Arc::new(Mutex::new(Vec::new()));
    let hold = waiting.clone();
    serve(&server, move |question| {
        hold.lock().unwrap().push(question.reply);
        true
    })
    .await
    .unwrap();
    let client = the_keyring_on(&bus).await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    let first = {
        let prompter = prompter.clone();
        tokio::spawn(async move { prompter.ask("unlock", HashMap::new()).await })
    };
    for _ in 0..200 {
        if !waiting.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(prompter.ask("unlock", HashMap::new()).await.is_err());
    let reply = waiting.lock().unwrap().pop().unwrap();
    reply.send(Some(Zeroizing::new("late".into()))).unwrap();
    let (answered, fd) = timeout(Duration::from_secs(5), first)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(answered);
    assert_eq!(read(fd), "late");
    // And once answered, the next one is taken again.
    let again = tokio::spawn({
        let prompter = prompter.clone();
        async move { prompter.ask("unlock", HashMap::new()).await }
    });
    for _ in 0..200 {
        if !waiting.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    waiting.lock().unwrap().pop().unwrap().send(None).unwrap();
    assert!(!again.await.unwrap().unwrap().0);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_screen_it_says_so() {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    serve(&server, |_| false).await.unwrap();
    let client = the_keyring_on(&bus).await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    assert!(prompter.ask("unlock", HashMap::new()).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn that_the_login_changed_reaches_the_screen() {
    let (_bus, _server, client) = serving(|question| {
        let said = format!("{}", question.login_changed);
        Some(Box::leak(said.into_boxed_str()))
    })
    .await;
    let prompter = PrompterProxy::new(&client).await.unwrap();
    let said = HashMap::from([(detail::LOGIN_CHANGED.to_owned(), "1".to_owned())]);
    let (_, fd) = prompter.ask("unlock", said).await.unwrap();
    assert_eq!(read(fd), "true");
    for other in ["0", "yes", ""] {
        let details = HashMap::from([(detail::LOGIN_CHANGED.to_owned(), other.to_owned())]);
        let (_, fd) = prompter.ask("unlock", details).await.unwrap();
        assert_eq!(read(fd), "false", "{other:?}");
    }
    let (_, fd) = prompter.ask("unlock", HashMap::new()).await.unwrap();
    assert_eq!(read(fd), "false");
}
