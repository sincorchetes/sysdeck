//! The mice and touchpads, and the settings of `wm.conf` that libinput takes for them. Only on
//! the bare screen: nested, they are the host's.

use sysdeck_compositor::reexports::input::{AccelProfile, ClickMethod, Device, ScrollMethod};

use crate::wmconf::input::{Accel, Click, Input, Pointer, Scroll};

/// A device that is a pointer, and whether it is a touchpad.
struct Known {
    device: Device,
    touchpad: bool,
}

#[derive(Default)]
pub struct Pointers {
    known: Vec<Known>,
}

/// How many devices are kept, so that a flood of them cannot grow the list.
const MOST: usize = 64;

fn report<T, E: std::fmt::Debug>(what: &str, result: Result<T, E>) {
    if let Err(error) = result {
        eprintln!("sysdeck-wm: {what} was not taken: {error:?}");
    }
}

/// Gives a device what the file said, for what it can do and was told.
fn apply(device: &mut Device, settings: &Pointer) {
    if let Some(on) = settings.tap
        && device.config_tap_finger_count() > 0
    {
        report("tapping", device.config_tap_set_enabled(on));
    }
    if let Some(on) = settings.natural_scroll
        && device.config_scroll_has_natural_scroll()
    {
        report(
            "natural scrolling",
            device.config_scroll_set_natural_scroll_enabled(on),
        );
    }
    if device.config_accel_is_available() {
        if let Some(accel) = settings.accel {
            let profile = match accel {
                Accel::Flat => AccelProfile::Flat,
                Accel::Adaptive => AccelProfile::Adaptive,
            };
            report("the acceleration", device.config_accel_set_profile(profile));
        }
        if let Some(thousandths) = settings.speed {
            report(
                "the speed",
                device.config_accel_set_speed(f64::from(thousandths) / 1000.0),
            );
        }
    }
    if let Some(on) = settings.disable_while_typing
        && device.config_dwt_is_available()
    {
        report("disabling while typing", device.config_dwt_set_enabled(on));
    }
    if let Some(click) = settings.click {
        let method = match click {
            Click::Areas => ClickMethod::ButtonAreas,
            Click::Fingers => ClickMethod::Clickfinger,
        };
        report("the click method", device.config_click_set_method(method));
    }
    if let Some(scroll) = settings.scroll {
        let method = match scroll {
            Scroll::TwoFinger => ScrollMethod::TwoFinger,
            Scroll::Edge => ScrollMethod::Edge,
            Scroll::Button => ScrollMethod::OnButtonDown,
            Scroll::Off => ScrollMethod::NoScroll,
        };
        report("the scroll method", device.config_scroll_set_method(method));
    }
    if let Some(on) = settings.middle_emulation {
        report(
            "middle emulation",
            device.config_middle_emulation_set_enabled(on),
        );
    }
    if let Some(on) = settings.left_handed
        && device.config_left_handed_is_available()
    {
        report("the left hand", device.config_left_handed_set(on));
    }
}

fn settings_for(input: &Input, touchpad: bool) -> &Pointer {
    match touchpad {
        true => &input.touchpad,
        false => &input.mouse,
    }
}

impl Pointers {
    /// Keeps a device if it is a pointer (and says what it is), and gives it the settings.
    pub fn add(&mut self, device: Device, input: &Input) {
        let pointer =
            device.has_capability(sysdeck_compositor::reexports::input::DeviceCapability::Pointer);
        if !pointer || self.known.len() >= MOST {
            return;
        }
        let touchpad = device.config_tap_finger_count() > 0;
        let mut known = Known { device, touchpad };
        apply(&mut known.device, settings_for(input, touchpad));
        self.known.push(known);
    }

    pub fn remove(&mut self, device: &Device) {
        self.known.retain(|known| known.device != *device);
    }

    /// The file changed: every device that is there gets it.
    pub fn apply_all(&mut self, input: &Input) {
        for known in &mut self.known {
            apply(&mut known.device, settings_for(input, known.touchpad));
        }
    }
}
