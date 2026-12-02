//! The colors, in a few profiles. The profile in use is chosen once at start (and again when
//! the user picks another); every panel asks for its colors here, so none has one of its own.

use std::sync::atomic::{AtomicU8, Ordering};

use ratatui::style::Color;

/// The colors a profile gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colors {
    pub base: Color,
    pub surface: Color,
    pub text: Color,
    pub accent: Color,
    pub muted: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

/// The profiles to choose from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Profile {
    /// Catppuccin Mocha, dark.
    #[default]
    Mocha,
    /// Catppuccin Latte, light.
    Latte,
    /// Gruvbox, dark.
    Gruvbox,
    /// The 16 colors of the terminal, for a console that has no more.
    Basic16,
}

impl Profile {
    pub const ALL: [Self; 4] = [Self::Mocha, Self::Latte, Self::Gruvbox, Self::Basic16];

    /// How the profile is written in the configuration.
    pub fn key(self) -> &'static str {
        match self {
            Self::Mocha => "mocha",
            Self::Latte => "latte",
            Self::Gruvbox => "gruvbox",
            Self::Basic16 => "basic16",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }

    pub fn colors(self) -> Colors {
        match self {
            Self::Mocha => Colors {
                base: Color::Rgb(30, 30, 46),
                surface: Color::Rgb(49, 50, 68),
                text: Color::Rgb(205, 214, 244),
                accent: Color::Rgb(137, 180, 250),
                muted: Color::Rgb(108, 112, 134),
                good: Color::Rgb(166, 227, 161),
                warn: Color::Rgb(249, 226, 175),
                bad: Color::Rgb(243, 139, 168),
            },
            Self::Latte => Colors {
                base: Color::Rgb(239, 241, 245),
                surface: Color::Rgb(204, 208, 218),
                text: Color::Rgb(76, 79, 105),
                accent: Color::Rgb(30, 102, 245),
                muted: Color::Rgb(124, 127, 147),
                good: Color::Rgb(64, 160, 43),
                warn: Color::Rgb(223, 142, 29),
                bad: Color::Rgb(210, 15, 57),
            },
            Self::Gruvbox => Colors {
                base: Color::Rgb(40, 40, 40),
                surface: Color::Rgb(60, 56, 54),
                text: Color::Rgb(235, 219, 178),
                accent: Color::Rgb(131, 165, 152),
                muted: Color::Rgb(146, 131, 116),
                good: Color::Rgb(184, 187, 38),
                warn: Color::Rgb(250, 189, 47),
                bad: Color::Rgb(251, 73, 52),
            },
            Self::Basic16 => Colors {
                base: Color::Black,
                surface: Color::DarkGray,
                text: Color::White,
                accent: Color::Cyan,
                muted: Color::Gray,
                good: Color::Green,
                warn: Color::Yellow,
                bad: Color::Red,
            },
        }
    }

    fn index(self) -> u8 {
        Self::ALL
            .iter()
            .position(|p| *p == self)
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or(0)
    }
}

static IN_USE: AtomicU8 = AtomicU8::new(0);

/// Makes `profile` the one every panel draws with from now on.
pub fn use_profile(profile: Profile) {
    IN_USE.store(profile.index(), Ordering::Relaxed);
}

/// The profile in use.
pub fn profile() -> Profile {
    Profile::ALL
        .get(usize::from(IN_USE.load(Ordering::Relaxed)))
        .copied()
        .unwrap_or_default()
}

fn colors() -> Colors {
    profile().colors()
}

pub fn base() -> Color {
    colors().base
}

pub fn surface() -> Color {
    colors().surface
}

pub fn text() -> Color {
    colors().text
}

pub fn accent() -> Color {
    colors().accent
}

pub fn muted() -> Color {
    colors().muted
}

pub fn good() -> Color {
    colors().good
}

pub fn warn() -> Color {
    colors().warn
}

pub fn bad() -> Color {
    colors().bad
}

#[cfg(test)]
mod tests;
