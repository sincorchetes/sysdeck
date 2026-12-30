//! Saving a login into a wired profile against a NetworkManager on a private bus: the profile
//! becomes the user's alone (audit of 2026-12-30, S-06), and the user is the one the session says.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod netconf_fake;

use netconf_fake::{PROFILE, fixture};
use sysdeck_core::eap::{
    Eap, Invalid, LoginError, Method, Password, own_user, save_login, user_named,
};

/// Root has no login of a person: the dashboard of root is nobody's session to save one in.
#[test]
fn the_user_a_profile_is_made_for_is_a_plain_name_and_never_root() {
    let named = |root, name: Option<&str>| user_named(root, name.map(str::to_owned));
    assert_eq!(named(false, Some("ana")).as_deref(), Some("ana"));
    assert_eq!(named(true, Some("ana")), None);
    assert_eq!(named(false, Some("ana bob")), None);
    assert_eq!(named(false, None), None);
}

fn login() -> Eap {
    let mut eap = Eap::new(Method::Peap);
    eap.identity = "ana".into();
    eap.password = Password::new("hunter2");
    eap.domain_suffix = "corp.example.org".into();
    eap
}

fn permissions(settings: &sysdeck_core::netconf::Settings) -> Option<Vec<String>> {
    let value = settings.get("connection")?.get("permissions")?;
    value.try_clone().ok()?.try_into().ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_login_makes_the_wired_profile_the_users_alone() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    save_login(&connection, PROFILE, &login(), Some("ana"))
        .await
        .unwrap();
    let stored = fixture.stored.lock().unwrap();
    assert_eq!(permissions(&stored), Some(vec!["user:ana".to_owned()]));
    assert!(stored["802-1x"].contains_key("identity"));
    assert!(stored["connection"].contains_key("type"), "the rest stays");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_plain_name_of_a_user_or_another_kind_of_profile_nothing_is_saved() {
    let fixture = fixture().await;
    let connection = fixture.bus.connect().await;
    for user in [None, Some(""), Some("ana,user:bob")] {
        let refused = save_login(&connection, PROFILE, &login(), user).await;
        assert_eq!(
            refused,
            Err(LoginError::Invalid(Invalid::NoUser)),
            "{user:?}"
        );
    }
    assert!(!fixture.stored.lock().unwrap().contains_key("802-1x"));
    assert!(permissions(&fixture.stored.lock().unwrap()).is_none());
}

const INNER: &str = "SYSDECK_EAP_SAVE_INNER";

/// The user is `$USER` when it is a plain name. The test may not set a variable of its own
/// process (that is `unsafe`), so it runs itself again with it.
#[test]
fn the_user_is_the_one_the_session_names_if_the_name_is_plain() {
    if let Some(expected) = std::env::var_os(INNER) {
        let expected = expected.to_string_lossy().into_owned();
        assert_eq!(own_user().unwrap_or_default(), expected);
        return;
    }
    for (user, expected) in [("ana", "ana"), ("ana bob", ""), ("", "")] {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "the_user_is_the_one_the_session_names_if_the_name_is_plain",
            ])
            .env(INNER, expected)
            .env("USER", user)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{user:?}: {said}");
        assert!(said.contains("1 passed"), "{said}");
    }
}
