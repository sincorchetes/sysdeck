//! What a key of the desktop changed, told as a passing notification: whatever shows the
//! notifications of the session shows it, as a bar of its level. With nobody to show it, the
//! key still did its work.

use std::collections::HashMap;
use std::time::Duration;

use rust_i18n::t;
use zbus::{Connection, Variant};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const PATIENCE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Volume {
        percent: u8,
        muted: bool,
    },
    Microphone {
        percent: u8,
        muted: bool,
    },
    Screen(u8),
    Keyboard(u8),
    NoiseCancelling(bool),
    Touchpad(bool),
    Wifi(bool),
    Bluetooth(bool),
    /// The airplane mode: on when every radio is off.
    Airplane(bool),
}

/// The words, and the level of the bar for what has one.
fn words(changed: Changed) -> (String, Option<u8>) {
    let (text, percent) = match changed {
        Changed::NoiseCancelling(true) => return (t!("osd.noise_on").into_owned(), None),
        Changed::NoiseCancelling(false) => return (t!("osd.noise_off").into_owned(), None),
        Changed::Touchpad(true) => return (t!("osd.touchpad_on").into_owned(), None),
        Changed::Touchpad(false) => return (t!("osd.touchpad_off").into_owned(), None),
        Changed::Wifi(true) => return (t!("osd.wifi_on").into_owned(), None),
        Changed::Wifi(false) => return (t!("osd.wifi_off").into_owned(), None),
        Changed::Bluetooth(true) => return (t!("osd.bluetooth_on").into_owned(), None),
        Changed::Bluetooth(false) => return (t!("osd.bluetooth_off").into_owned(), None),
        Changed::Airplane(true) => return (t!("osd.airplane_on").into_owned(), None),
        Changed::Airplane(false) => return (t!("osd.airplane_off").into_owned(), None),
        Changed::Volume {
            percent,
            muted: false,
        } => (t!("osd.volume"), percent),
        Changed::Volume {
            percent,
            muted: true,
        } => (t!("osd.muted"), percent),
        Changed::Microphone {
            percent,
            muted: false,
        } => (t!("osd.microphone"), percent),
        Changed::Microphone {
            percent,
            muted: true,
        } => (t!("osd.microphone_off"), percent),
        Changed::Screen(percent) => (t!("osd.brightness"), percent),
        Changed::Keyboard(percent) => (t!("osd.keyboard"), percent),
    };
    (format!("{text}  {percent}%"), Some(percent))
}

async fn show_on(session: &Connection, changed: Changed) -> zbus::Result<()> {
    let (summary, percent) = words(changed);
    // The hints that on-screen displays understand: one takes the place of the one before.
    let mut hints: HashMap<&str, Variant<'_>> =
        HashMap::from([("x-canonical-private-synchronous", Variant::from("sysdeck"))]);
    if let Some(percent) = percent {
        hints.insert("value", Variant::I32(i32::from(percent)));
    }
    let arguments = (
        "sysdeck",
        0u32,
        "",
        summary,
        "",
        Vec::<&str>::new(),
        hints,
        -1i32,
    );
    session
        .call_method(Some(SERVICE), PATH, Some(SERVICE), "Notify", &arguments)
        .await
        .map(|_| ())
}

pub async fn show(changed: Changed) {
    let told = async {
        let session = Connection::session().await?;
        show_on(&session, changed).await
    };
    if let Ok(Err(error)) = tokio::time::timeout(PATIENCE, told).await {
        eprintln!("sysdeck: nobody to show it to: {error}");
    }
}

#[cfg(test)]
mod tests;
