//! Who the agent answers: the connection that holds the name of NetworkManager, and nobody else.

use zbus::Proxy;

use super::{
    tests::{Rig, get, names, path, rig, save, wifi},
    *,
};
use crate::prompt::tests::Script;

const UUID: &str = "f29a0c5e-1111-4222-8333-444455556666";
const WIFI: &str = "802-11-wireless-security";
const AGENT: &str = "org.sysdeck.test.agent";

/// Another program of the system bus, which is not NetworkManager.
async fn stranger(rig: &Rig) -> Proxy<'static> {
    let connection = rig._bus.connect().await;
    Proxy::new(
        &connection,
        AGENT,
        PATH,
        "org.freedesktop.NetworkManager.SecretAgent",
    )
    .await
    .unwrap()
}

fn is_denied(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, ..) if name.ends_with(".AccessDenied"))
        || matches!(error, zbus::Error::FDO(denied) if matches!(**denied, fdo::Error::AccessDenied(_)))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_networkmanager_is_given_no_secret() {
    let rig = rig("caller-get", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, Some("the wifi password"))).await;
    assert!(get(&rig, wifi(UUID, None), WIFI, 0).await.is_ok());
    let stranger = stranger(&rig).await;

    let refused = stranger
        .call::<_, _, Settings>(
            "GetSecrets",
            &(wifi(UUID, None), path(), WIFI, Vec::<String>::new(), 0_u32),
        )
        .await
        .unwrap_err();

    assert!(is_denied(&refused), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_networkmanager_keeps_and_forgets_nothing() {
    let rig = rig("caller-write", true, true, Script::typing(&[])).await;
    save(&rig, wifi(UUID, Some("the wifi password"))).await;
    let before = names(&rig);
    let stranger = stranger(&rig).await;

    let kept = stranger
        .call::<_, _, ()>("SaveSecrets", &(wifi(UUID, Some("another")), path()))
        .await
        .unwrap_err();
    let forgotten = stranger
        .call::<_, _, ()>("DeleteSecrets", &(wifi(UUID, None), path()))
        .await
        .unwrap_err();

    assert!(is_denied(&kept), "{kept}");
    assert!(is_denied(&forgotten), "{forgotten}");
    assert_eq!(names(&rig), before);
    let still = get(&rig, wifi(UUID, None), WIFI, 0).await.unwrap();
    assert_eq!(super::tests::psk_of(&still), "the wifi password");
}
