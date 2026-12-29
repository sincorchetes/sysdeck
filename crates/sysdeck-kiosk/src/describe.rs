//! The lines the program prints, built apart from the card so they can be tested.

use std::fmt::Write;

use crate::cpu::Share;
use crate::keys::Outcome;

/// One connector of the card: its name, whether something is plugged in and its first mode
/// (width, height, refresh rate).
pub fn output_line(name: &str, state: &str, mode: Option<(u16, u16, u32)>, used: bool) -> String {
    let mark = if used { "*" } else { " " };
    let mut line = format!("{mark} {name:<12} {state:<13}");
    if let Some((w, h, hz)) = mode {
        let _ = write!(line, " {w}x{h} at {hz} Hz");
    }
    line
}

/// The processor share, with what ran in the program apart from what the kernel did for it.
pub fn cpu_line(cpu: Option<Share>) -> String {
    match cpu {
        Some(share) => format!(
            "cpu          {:.2} % of one core (user {:.2} %, system {:.2} %)",
            share.total(),
            share.user,
            share.system
        ),
        None => "cpu          unknown".to_owned(),
    }
}

#[cfg(test)]
mod tests;

/// What the kiosk did with a key that it read, as one line (`sysdeck-kiosk --keys`).
pub fn key_line(outcome: Outcome) -> String {
    match outcome {
        Outcome::Forward(key) => format!(
            "key          {} {} at {} ms",
            key.code,
            if key.pressed { "pressed" } else { "released" },
            key.time
        ),
        Outcome::Switch(console) => format!("console      {console} asked for"),
        Outcome::Dropped => "dropped      the end of a request for a console".to_owned(),
    }
}
