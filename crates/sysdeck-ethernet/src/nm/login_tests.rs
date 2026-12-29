//! Making a saved wired profile log in, against the fake NetworkManager.

use sysdeck_core::eap::{Eap, Method, Password};

use super::*;
use crate::fake::{ETH0, Fake, PROFILE};

fn peap() -> Eap {
    let mut eap = Eap::new(Method::Peap);
    eap.identity = "ana".into();
    eap.password = Password::new("hunter2");
    eap.domain_suffix = "corp.example.org".into();
    eap
}

fn save(profile: &str, login: Eap, reapply: bool) -> Command {
    Command::SaveLogin {
        interface: ETH0.into(),
        profile: profile.into(),
        login: Box::new(login),
        reapply,
    }
}

async fn run(fake: &Fake, command: Command) -> Result<Reply, String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
}

#[tokio::test]
async fn a_login_is_saved_in_the_profile_and_an_interface_in_use_is_connected_again() {
    let fake = Fake::start().await;
    assert_eq!(
        run(&fake, save(PROFILE, peap(), true)).await,
        Ok(Reply::Done)
    );
    assert_eq!(
        fake.log(),
        [
            "Update login=ana".to_owned(),
            format!("Activate {PROFILE} {ETH0} /")
        ]
    );
}

#[tokio::test]
async fn an_interface_that_is_down_is_saved_and_not_connected() {
    let fake = Fake::start().await;
    run(&fake, save(PROFILE, peap(), false)).await.unwrap();
    assert_eq!(fake.log(), ["Update login=ana"]);
}

#[tokio::test]
async fn a_login_that_does_not_pass_the_checks_is_not_saved_and_nothing_is_activated() {
    let fake = Fake::start().await;
    let mut no_password = peap();
    no_password.password = None;
    assert!(run(&fake, save(PROFILE, no_password, true)).await.is_err());
    let mut bad_path = Eap::new(Method::Tls);
    bad_path.identity = "ana".into();
    bad_path.client_certificate = "../x".into();
    bad_path.private_key = "/k".into();
    assert!(run(&fake, save(PROFILE, bad_path, true)).await.is_err());
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_profile_outside_the_saved_ones_is_never_called() {
    let fake = Fake::start().await;
    assert!(
        run(&fake, save("/org/bluez/hci0", peap(), true))
            .await
            .is_err()
    );
    assert!(run(&fake, save(ETH0, peap(), true)).await.is_err());
    assert!(fake.log().is_empty());
}
