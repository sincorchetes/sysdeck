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
            // The values the desktop draws with too.
            Self::Mocha | Self::Latte | Self::Gruvbox => {
                exact(sysdeck_look::colors(Some(self.key())))
            }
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

fn exact(look: sysdeck_look::Colors) -> Colors {
    let color = |sysdeck_look::Rgb(red, green, blue)| Color::Rgb(red, green, blue);
    Colors {
        base: color(look.base),
        surface: color(look.surface),
        text: color(look.text),
        accent: color(look.accent),
        muted: color(look.muted),
        good: color(look.good),
        warn: color(look.warn),
        bad: color(look.bad),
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
