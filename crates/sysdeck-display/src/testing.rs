//! What the tests of the panel share: two lights, a panel that has them, and the keys.

use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use crate::{
    bus::Command,
    job::Message,
    model::{Device, Subsystem},
    panel::DisplayPanel,
};

pub fn screen() -> Device {
    Device {
        subsystem: Subsystem::Backlight,
        name: "intel_backlight".into(),
        kind: "raw".into(),
        value: 48000,
        max: 96000,
    }
}

pub fn keyboard() -> Device {
    Device {
        subsystem: Subsystem::Leds,
        name: "asus::kbd_backlight".into(),
        kind: String::new(),
        value: 1,
        max: 3,
    }
}

pub fn loaded() -> DisplayPanel {
    let mut panel = DisplayPanel::new();
    panel.apply(Box::new(Message::Devices(vec![screen(), keyboard()])));
    panel
}

pub fn press(panel: &mut DisplayPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

pub fn sent(panel: &mut DisplayPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}
