use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{OwnedVariant, interface};

use super::*;

type Seen = Arc<Mutex<Vec<(String, i32, bool)>>>;

struct Daemon(Seen);

#[interface(name = "org.freedesktop.Notifications")]
impl Daemon {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        _app: String,
        _replaces: u32,
        _icon: String,
        summary: String,
        _body: String,
        _actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        timeout: i32,
    ) -> u32 {
        // How long it stays is left to whoever shows it.
        assert_eq!(timeout, -1);
        let value = match hints.get("value").map(|v| &**v) {
            Some(Variant::I32(value)) => *value,
            _ => -1,
        };
        let passing = hints.contains_key("x-canonical-private-synchronous");
        self.0.lock().unwrap().push((summary, value, passing));
        1
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_level_goes_with_the_words_as_a_passing_notice() {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    let seen = Seen::default();
    let daemon = Daemon(seen.clone());
    server.object_server().at(PATH, daemon).await.unwrap();
    server.request_name(SERVICE).await.unwrap();

    show_on(&bus.connect().await, Changed::Screen(45))
        .await
        .unwrap();

    let seen = seen.lock().unwrap();
    assert_eq!(*seen, [("Brightness  45%".to_owned(), 45, true)]);
}

#[test]
fn each_change_has_its_words() {
    let said = |changed| words(changed).0;
    let (percent, muted) = (30, false);
    assert_eq!(said(Changed::Volume { percent, muted }), "Volume  30%");
    assert_eq!(
        said(Changed::Microphone { percent, muted }),
        "Microphone  30%"
    );
    let muted = true;
    assert_eq!(said(Changed::Volume { percent, muted }), "Muted  30%");
    assert_eq!(
        said(Changed::Microphone { percent, muted }),
        "Microphone off  30%"
    );
    assert_eq!(said(Changed::Keyboard(66)), "Keyboard light  66%");
    assert_eq!(words(Changed::Keyboard(66)).1, Some(66));
    for (changed, text) in [
        (Changed::NoiseCancelling(true), "Noise cancelling on"),
        (Changed::NoiseCancelling(false), "Noise cancelling off"),
        (Changed::Touchpad(true), "Touchpad on"),
        (Changed::Touchpad(false), "Touchpad off"),
        (Changed::Wifi(true), "Wi-Fi on"),
        (Changed::Wifi(false), "Wi-Fi off"),
        (Changed::Bluetooth(true), "Bluetooth on"),
        (Changed::Bluetooth(false), "Bluetooth off"),
        (Changed::Airplane(true), "Airplane mode on"),
        (Changed::Airplane(false), "Airplane mode off"),
    ] {
        assert_eq!(words(changed), (text.to_owned(), None));
    }
}
