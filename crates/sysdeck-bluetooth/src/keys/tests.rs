use super::*;
use crate::fake::Fake;

#[tokio::test]
async fn the_adapter_is_read_and_switched_and_what_it_is_afterwards_is_said() {
    let fake = Fake::start(None).await;
    let bluez = Bluez::new(fake.bus.connect().await);

    assert_eq!(read(&bluez).await, Ok(Some(true)));
    assert_eq!(switch(&bluez, false).await, Ok(Some(false)));
    assert_eq!(switch(&bluez, true).await, Ok(Some(true)));
    assert_eq!(fake.log(), ["Powered false", "Powered true"]);
}

#[tokio::test]
async fn without_bluez_on_the_bus_there_is_no_radio_and_nothing_is_asked_of_it() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let bluez = Bluez::new(bus.connect().await);

    assert_eq!(read(&bluez).await, Ok(None));
    assert_eq!(switch(&bluez, true).await, Ok(None));
}
