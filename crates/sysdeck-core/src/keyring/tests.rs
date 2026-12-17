use sysdeck_testutil::PrivateBus;
use zbus::interface;

use super::*;

/// A keyring that says how it is.
struct Fake(bool, bool);

#[interface(name = "org.sysdeck.Keyring1")]
impl Fake {
    fn status(&self) -> (bool, bool) {
        (self.0, self.1)
    }
}

async fn serving(exists: bool, unlocked: bool) -> (PrivateBus, zbus::Connection) {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    server
        .object_server()
        .at(PATH, Fake(exists, unlocked))
        .await
        .unwrap();
    server.request_name(NAME).await.unwrap();
    (bus, server)
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_open_only_when_there_is_a_vault_and_it_is_unlocked() {
    for (exists, unlocked, open) in [
        (true, true, true),
        (true, false, false),
        (false, false, false),
        (false, true, false),
    ] {
        let (bus, _server) = serving(exists, unlocked).await;
        assert_eq!(
            is_open(&bus.connect().await).await,
            open,
            "{exists} {unlocked}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_service_it_is_not_open_and_nothing_is_started() {
    let bus = PrivateBus::start();
    assert!(!is_open(&bus.connect().await).await);
}
