use super::*;
use crate::fake::Fake;

async fn client(fake: &Fake) -> NetworkManager {
    NetworkManager::new(fake.bus.connect().await)
}

#[tokio::test]
async fn the_radio_is_read_and_switched_and_what_it_is_afterwards_is_said() {
    let fake = Fake::start().await;
    let manager = client(&fake).await;

    assert_eq!(manager.radio_enabled().await, Ok(true));
    assert_eq!(switch(&manager, false).await, Ok(false));
    assert_eq!(manager.radio_enabled().await, Ok(false));
    assert_eq!(switch(&manager, true).await, Ok(true));
    assert_eq!(fake.log(), ["Radio false", "Radio true"]);
}

#[tokio::test]
async fn without_networkmanager_on_the_bus_it_is_an_error_and_not_a_panic() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let manager = NetworkManager::new(bus.connect().await);

    assert!(manager.radio_enabled().await.is_err());
    assert!(switch(&manager, true).await.is_err());
}
