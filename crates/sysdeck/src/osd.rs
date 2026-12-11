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
    Volume { percent: u8, muted: bool },
    Microphone { percent: u8, muted: bool },
    Screen(u8),
    Keyboard(u8),
}

/// The words and the level of the bar.
fn words(changed: Changed) -> (String, u8) {
    let (text, percent) = match changed {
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
    (format!("{text}  {percent}%"), percent)
}

async fn show_on(session: &Connection, changed: Changed) -> zbus::Result<()> {
    let (summary, percent) = words(changed);
    // The hints that on-screen displays understand: one takes the place of the one before.
    let hints: HashMap<&str, Variant<'_>> = HashMap::from([
        ("value", Variant::I32(i32::from(percent))),
        ("x-canonical-private-synchronous", Variant::from("sysdeck")),
    ]);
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
