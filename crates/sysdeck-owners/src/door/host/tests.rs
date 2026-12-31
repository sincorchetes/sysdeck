//! What came in at a door is served, for as long as it stays: this test program is the owner (a
//! probe of the test tells it, as the user's own build standing in for root's).

use sysdeck_testutil::TempDir;
use zbus::interface;

use super::super::{Place, Role, connection, place::open_in};
use super::*;
use crate::testing::probe_of_this_program;

const PLACE: Place = Place {
    folder: "sysdeck-host",
};

struct Hello;

#[interface(name = "org.sysdeck.Hello1")]
impl Hello {
    fn say(&self) -> String {
        "hello".into()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_that_came_in_is_served_until_it_hangs_up() {
    let Some(probe) = probe_of_this_program() else {
        return;
    };
    let runtime = TempDir::for_sockets("ow-host");
    let listener = open_in(&runtime.path().join(PLACE.folder)).unwrap();
    tokio::spawn(serve_owners(listener, probe, "a test", "/hello", || Hello));
    let owner = connection(&PLACE.path_in(runtime.path()), Role::Owner, || {})
        .await
        .unwrap();
    let hello = zbus::Proxy::new(&owner, "org.sysdeck.Hello1", "/hello", "org.sysdeck.Hello1")
        .await
        .unwrap();
    // A second call, a while after it came in: the connection is still served.
    for _ in 0..2 {
        let said: String = hello.call("Say", &()).await.unwrap();
        assert_eq!(said, "hello");
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}
