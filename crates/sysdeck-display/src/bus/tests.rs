use super::*;
use crate::{
    fake::Fake,
    testing::{keyboard, screen},
};

fn set(device: &Device, value: u32) -> Command {
    Command::Set {
        subsystem: device.subsystem,
        name: device.name.clone(),
        value,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_brightness_is_asked_of_the_session_of_the_user_from_a_key_press() {
    let fake = Fake::start(false).await;
    let logind = Logind::new(fake.client().await);
    let lights = [screen(), keyboard()];
    logind.run(&set(&lights[0], 52800), &lights).await.unwrap();
    logind.run(&set(&lights[1], 0), &lights).await.unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            "backlight intel_backlight 52800 true",
            "leds asus::kbd_backlight 0 true"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_a_light_that_was_read_or_is_out_of_its_range_is_refused_before_it_is_sent() {
    let fake = Fake::start(false).await;
    let logind = Logind::new(fake.client().await);
    let lights = [screen(), keyboard()];
    let stranger = Command::Set {
        subsystem: Subsystem::Backlight,
        name: "../../etc/passwd".into(),
        value: 5,
    };
    assert!(logind.run(&stranger, &lights).await.is_err());
    // The right name, the wrong kind of light.
    let wrong_kind = Command::Set {
        subsystem: Subsystem::Leds,
        name: "intel_backlight".into(),
        value: 5,
    };
    assert!(logind.run(&wrong_kind, &lights).await.is_err());
    assert!(
        logind.run(&set(&lights[0], 96001), &lights).await.is_err(),
        "over the maximum"
    );
    assert!(
        logind.run(&set(&lights[0], 0), &lights).await.is_err(),
        "a screen is not turned off"
    );
    assert!(fake.calls.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_logind_is_told_in_its_words() {
    let fake = Fake::start(true).await;
    let lights = [screen()];
    let reason = Logind::new(fake.client().await)
        .run(&set(&lights[0], 5000), &lights)
        .await
        .unwrap_err();
    assert_eq!(reason, "Session is not active");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_logind_it_fails_and_says_why() {
    let bus = sysdeck_testutil::PrivateBus::start();
    let lights = [screen()];
    let error = Logind::new(bus.connect().await)
        .run(&set(&lights[0], 5000), &lights)
        .await
        .unwrap_err();
    assert!(!error.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_asks_nothing_of_logind() {
    let fake = Fake::start(false).await;
    Logind::new(fake.client().await)
        .run(&Command::Refresh, &[])
        .await
        .unwrap();
    assert!(fake.calls.lock().unwrap().is_empty());
    assert!(!Command::Refresh.rereads());
}
