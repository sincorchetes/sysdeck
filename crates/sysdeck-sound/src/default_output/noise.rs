//! Noise reduction, as far as the system already has it: a source that is a filter (a virtual
//! one that PipeWire, `rnnoise`, an echo canceller or a program made, taking the noise out of a
//! microphone). Nothing is loaded here, and no module is asked for: reducing noise is making
//! that source the one in use, and not reducing it is making a microphone the one in use.

use crate::model::Device;

/// What a source calls itself when it is a filter, in its name or in its description.
const MARKS: [&str; 5] = [
    "rnnoise",
    "noise",
    "echo-cancel",
    "echo_cancel",
    "noisetorch",
];
/// What the names of real devices begin with: a headset that says it cancels noise is still a
/// microphone, not a filter.
const REAL: [&str; 2] = ["alsa_input.", "bluez_input."];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Noise {
    /// Whether the source in use is a filter.
    pub reduced: bool,
    /// The source that choosing the entry makes the one in use: a microphone to stop reducing
    /// the noise, a filter to start.
    pub switch_to: String,
}

fn is_filter(device: &Device) -> bool {
    let name = device.id.to_lowercase();
    if REAL.iter().any(|real| name.starts_with(real)) {
        return false;
    }
    let label = device.label.to_lowercase();
    MARKS
        .iter()
        .any(|mark| name.contains(mark) || label.contains(mark))
}

/// `None` unless there is at least one filter and one microphone that is not one.
pub fn of(devices: &[Device]) -> Option<Noise> {
    let inputs = || devices.iter().filter(|device| !device.output);
    let reduced = inputs()
        .find(|device| device.default)
        .is_some_and(is_filter);
    let target = inputs().find(|device| is_filter(device) != reduced)?;
    inputs()
        .any(|device| is_filter(device) == reduced)
        .then(|| Noise {
            reduced,
            switch_to: target.id.clone(),
        })
}

#[cfg(test)]
mod tests;
