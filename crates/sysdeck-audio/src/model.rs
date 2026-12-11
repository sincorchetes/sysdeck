//! What the panel shows, in its own terms. Everything the sound server sends is untrusted: texts
//! are cleaned and cut and the lists are bounded before they are kept.

/// Most of each thing kept from the server.
pub const MAX_DEVICES: usize = 64;
pub const MAX_STREAMS: usize = 128;
pub const MAX_CARDS: usize = 32;
pub const MAX_PROFILES: usize = 32;
/// Most channels of a volume (a 7.1 stream has eight).
pub const MAX_CHANNELS: usize = 32;
/// The longest text taken, and the longest name that is sent back to the server.
pub const MAX_TEXT: usize = 120;
const MAX_NAME: usize = 255;

/// The raw volume that is 100 %.
pub const NORM: u32 = 0x1_0000;
/// The loudest the panel sets, in percent: past 100 the sound is amplified and may distort.
pub const MAX_PERCENT: u32 = 150;
/// What one key press changes, in percent.
pub const STEP: u32 = 5;

/// A text from the server: control characters replaced, and bounded.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Whether `name` can be sent back to the server as it is: not empty, not long, and no control
/// character (which also keeps out the NUL that cannot be in a C string).
pub fn plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME && !name.chars().any(char::is_control)
}

/// The volume of a set of channels, in percent: their average, rounded.
pub fn percent(raw: &[u32]) -> u32 {
    if raw.is_empty() {
        return 0;
    }
    let sum: u64 = raw.iter().map(|v| u64::from(*v)).sum();
    let whole = u64::from(NORM) * raw.len() as u64;
    u32::try_from((sum * 100 + whole / 2) / whole).unwrap_or(u32::MAX)
}

/// The percent one press away: the nearest multiple of the step in that direction, so a level
/// that is not one lands on one at the first press.
pub fn nudged(now: u32, up: bool) -> u32 {
    if up {
        (now / STEP).saturating_add(1).saturating_mul(STEP)
    } else {
        now.saturating_sub(1) / STEP * STEP
    }
}

/// The channels at `target` percent (at most [`MAX_PERCENT`]), keeping the balance between
/// them: each is scaled by the same amount. Silent channels all go to the same level.
pub fn at_percent(raw: &[u32], target: u32) -> Vec<u32> {
    let level = u64::from(NORM) * u64::from(target.min(MAX_PERCENT)) / 100;
    let top = u64::from(NORM) * u64::from(MAX_PERCENT) / 100;
    let channels = raw.len().clamp(1, MAX_CHANNELS);
    let sum: u64 = raw.iter().map(|v| u64::from(*v)).sum();
    let average = sum / channels as u64;
    (0..channels)
        .map(|at| {
            let value = match (raw.get(at), average) {
                (Some(v), a) if a > 0 => u64::from(*v) * level / a,
                _ => level,
            };
            u32::try_from(value.min(top)).unwrap_or(u32::MAX)
        })
        .collect()
}

/// Which thing a volume or a mute is for, by the number the server gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Output(u32),
    Input(u32),
    Stream(u32),
}

/// An output (a sink) or an input (a source).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub index: u32,
    /// What the server calls it, which is what is sent back to make it the default.
    pub id: String,
    pub label: String,
    pub output: bool,
    pub volume: Vec<u32>,
    pub muted: bool,
    pub default: bool,
    /// The connector in use: speakers, headphones, HDMI.
    pub port: Option<String>,
}

impl Device {
    pub fn target(&self) -> Target {
        if self.output {
            Target::Output(self.index)
        } else {
            Target::Input(self.index)
        }
    }
}

/// An application that is playing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub index: u32,
    pub app: String,
    pub label: String,
    pub volume: Vec<u32>,
    pub muted: bool,
    /// Paused by the application.
    pub corked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub label: String,
    pub available: bool,
}

/// A sound card and the ways it can be set up (stereo, headset, off).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub index: u32,
    pub label: String,
    pub profiles: Vec<Profile>,
    pub active: Option<String>,
}

impl Card {
    /// The profile after the active one that the card can use, going round: what `p` offers.
    pub fn next_profile(&self) -> Option<&Profile> {
        let at = self
            .profiles
            .iter()
            .position(|p| Some(&p.name) == self.active.as_ref())
            .unwrap_or(self.profiles.len().saturating_sub(1));
        let after = self.profiles.iter().skip(at + 1).chain(&self.profiles);
        let mut after = after;
        after.find(|p| p.available && Some(&p.name) != self.active.as_ref())
    }
}

/// Everything, read at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// What the server calls itself: `PulseAudio (on PipeWire 1.6.11)`.
    pub server: String,
    pub devices: Vec<Device>,
    pub streams: Vec<Stream>,
    pub cards: Vec<Card>,
}

#[cfg(test)]
mod tests;
