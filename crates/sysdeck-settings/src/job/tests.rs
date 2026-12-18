use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use sysdeck_core::clipboard::{NAME, PATH};
use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;

struct Fake(Arc<AtomicUsize>);

#[interface(name = "org.sysdeck.Clipboard1")]
impl Fake {
    async fn reload(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_history_is_told_to_read_its_settings_again() {
    let bus = PrivateBus::start();
    let calls = Arc::new(AtomicUsize::new(0));
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Fake(calls.clone()))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    assert!(reload_clipboard(&bus.connect().await).await);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_history_that_is_not_running_is_not_an_error() {
    let bus = PrivateBus::start();
    assert!(!reload_clipboard(&bus.connect().await).await);
}

struct FakePrinting(Arc<AtomicUsize>);

#[interface(name = "org.sysdeck.Printing1")]
impl FakePrinting {
    async fn reload(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_printing_service_is_told_to_read_its_settings_again() {
    let bus = PrivateBus::start();
    let calls = Arc::new(AtomicUsize::new(0));
    let server = bus.connect().await;
    server
        .object_server()
        .at(
            sysdeck_core::printing_service::PATH,
            FakePrinting(calls.clone()),
        )
        .await
        .unwrap();
    server
        .request_name(sysdeck_core::printing_service::NAME)
        .await
        .unwrap();
    assert!(reload_printing(&bus.connect().await).await);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_printing_service_that_is_not_running_is_not_an_error() {
    let bus = PrivateBus::start();
    assert!(!reload_printing(&bus.connect().await).await);
}

#[test]
fn only_the_changes_of_a_service_that_reads_its_own_settings_tell_it() {
    use crate::model::{Change, ClipboardChange};
    assert_eq!(
        reader_of(&Change::Clipboard(ClipboardChange::Pause(true))),
        Some(Reader::Clipboard)
    );
    assert_eq!(
        reader_of(&Change::PrintingTitles(true)),
        Some(Reader::Printing)
    );
    assert_eq!(reader_of(&Change::AsciiIcons(true)), None);
}
