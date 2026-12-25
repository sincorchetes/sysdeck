//! The touchpads, and the key of a laptop that turns them off and on. Only on the bare screen:
//! nested, they are the host's.

use std::ffi::{OsStr, OsString};

use sysdeck_compositor::reexports::input::{Device, SendEventsMode};

use crate::state::State;

#[derive(Default)]
pub struct Touchpads {
    devices: Vec<Device>,
    off: bool,
    /// The swipe of three fingers that is going on, which is the compositor's.
    pub swipe: Option<crate::swipe::Swipe>,
}

impl Touchpads {
    /// Keeps a device if it is a touchpad: a touch of it is a click, and it starts as the others
    /// are.
    pub fn add(&mut self, mut device: Device) {
        if device.config_tap_finger_count() == 0 {
            return;
        }
        if let Err(error) = device.config_tap_set_enabled(true) {
            eprintln!("sysdeck-wm: tapping could not be turned on: {error:?}");
        }
        set(&mut device, self.off);
        self.devices.push(device);
    }

    pub fn remove(&mut self, device: &Device) {
        self.devices.retain(|kept| kept != device);
    }

    /// Turns them off or on. `None` with no touchpad, else whether they are on now.
    fn toggle(&mut self) -> Option<bool> {
        if self.devices.is_empty() {
            return None;
        }
        self.off = !self.off;
        for device in &mut self.devices {
            set(device, self.off);
        }
        Some(!self.off)
    }
}

fn set(device: &mut Device, off: bool) {
    let mode = if off {
        SendEventsMode::DISABLED
    } else {
        SendEventsMode::ENABLED
    };
    if let Err(error) = device.config_send_events_set_mode(mode) {
        eprintln!("sysdeck-wm: the touchpad could not be changed: {error:?}");
    }
}

impl State {
    /// The key was pressed; `sysdeck` says how they were left.
    pub fn toggle_touchpad(&mut self) {
        if let Some(on) = self.touchpads.toggle() {
            let word = if on { "on" } else { "off" };
            let arguments = [OsString::from("--touchpad"), OsString::from(word)];
            self.start(OsStr::new("sysdeck"), &arguments);
        }
    }
}
