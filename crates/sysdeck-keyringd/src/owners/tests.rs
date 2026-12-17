use super::*;

#[test]
fn the_owners_are_the_tui_the_window_the_helper_of_the_login_and_the_search() {
    assert_eq!(
        OWNERS,
        [
            "sysdeck",
            "sysdeck-window",
            "sysdeck-keyring-login",
            "sysdeck-keyring-search"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn on_the_bus_a_program_of_the_user_that_is_not_called_like_one_is_refused() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let other = bus.connect().await;
    let name = other.unique_name().unwrap().to_string();
    let owners = on_the_bus(bus.connect().await);
    // This test is a program of the user, and is not called `sysdeck`.
    assert!(matches!(
        owners.check(&name).await,
        Err(Denied::NotOwner(_))
    ));
}
