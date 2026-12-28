//! Integration test: what a service answers when it was not given its files crosses a bus with
//! the name of the service, and the client recognises it by that name alone.

use sysdeck_core::grant::{self, Grant};
use sysdeck_testutil::PrivateBus;
use zbus::{fdo, interface};

const NAME: &str = "org.sysdeck.Groups1";
const PATH: &str = "/org/sysdeck/Groups1";

struct Refuses(Grant);

#[interface(name = "org.sysdeck.Groups1")]
impl Refuses {
    fn write(&self) -> fdo::Result<()> {
        Err(self.0.refused())
    }

    fn denied(&self) -> fdo::Result<()> {
        Err(fdo::Error::AccessDenied("not allowed".into()))
    }
}

async fn call(grant: Grant, method: &str) -> zbus::Error {
    let bus = PrivateBus::start();
    let _server = bus
        .builder()
        .name(NAME)
        .serve_at(PATH, Refuses(grant))
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    client
        .call_method(Some(NAME), PATH, Some(NAME), method, &())
        .await
        .unwrap_err()
}

#[tokio::test]
async fn the_answer_arrives_with_the_name_of_the_service_and_its_words() {
    let error = call(grant::GROUPS, "Write").await;
    let zbus::Error::MethodError(name, said, _) = &error else {
        panic!("{error:?}");
    };
    assert_eq!(name.as_str(), "org.sysdeck.Groups1.Error.NotGranted");
    let said = said.as_deref().unwrap();
    assert!(said.contains("sysdeck-grant enable groupd"), "{said}");
    assert!(grant::GROUPS.is_refusal(&error));
    assert!(!grant::REPOSITORIES.is_refusal(&error));
}

#[tokio::test]
async fn the_answer_of_another_service_or_another_refusal_is_not_taken_for_it() {
    let other = call(grant::SYSCTL, "Write").await;
    assert!(grant::SYSCTL.is_refusal(&other));
    assert!(!grant::GROUPS.is_refusal(&other));
    let denied = call(grant::GROUPS, "Denied").await;
    assert!(!grant::GROUPS.is_refusal(&denied), "{denied:?}");
}
