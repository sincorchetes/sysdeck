//! The lines the program prints, built apart from the card so they can be tested.

use std::fmt::Write;

use crate::cpu::Share;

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
