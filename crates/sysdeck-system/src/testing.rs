//! What the tests of the panel share: a reading, a panel that has it, and the keys.

use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use crate::{
    bus::Command,
    job::Message,
    model::{Host, Locale, Snapshot, Time},
    panel::SystemPanel,
};

pub fn snapshot() -> Snapshot {
    Snapshot {
        host: Some(Host {
            hostname: "tank-live".into(),
            static_name: "tank".into(),
            pretty: "Tank".into(),
            chassis: "desktop".into(),
            os: "NixOS 26.05".into(),
            kernel: "6.18.63".into(),
        }),
        time: Some(Time {
            zone: "Europe/Madrid".into(),
            usec: 1_780_000_000 * 1_000_000,
            ntp: true,
            can_ntp: true,
            synchronized: true,
            local_rtc: false,
        }),
        locale: Some(Locale {
            lang: "en_US.UTF-8".into(),
            variables: vec!["LANG=en_US.UTF-8".into()],
            keymap: "us".into(),
            x11_layout: String::new(),
        }),
        zones: vec!["Europe/Madrid".into(), "UTC".into()],
        declarative: false,
    }
}

pub fn loaded() -> SystemPanel {
    let mut panel = SystemPanel::new();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    panel
}

pub fn press(panel: &mut SystemPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

pub fn sent(panel: &mut SystemPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}
