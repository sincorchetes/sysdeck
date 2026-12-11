//! The colors of sysdeck, in one place: the dashboard and every part of the desktop take them
//! from here, in the profile the user chose in the settings (`profile` of `config.toml`).

#![forbid(unsafe_code)]

mod chosen;
#[cfg(test)]
mod testing;
mod watch;

pub use chosen::{current, in_folder};
pub use watch::Watch;

/// Red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// The colors a profile gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Colors {
    pub base: Rgb,
    pub surface: Rgb,
    pub text: Rgb,
    pub accent: Rgb,
    pub muted: Rgb,
    pub good: Rgb,
    pub warn: Rgb,
    pub bad: Rgb,
}

/// Catppuccin Mocha, dark: the one used when none was chosen.
pub const MOCHA: Colors = Colors {
    base: Rgb(30, 30, 46),
    surface: Rgb(49, 50, 68),
    text: Rgb(205, 214, 244),
    accent: Rgb(137, 180, 250),
    muted: Rgb(108, 112, 134),
    good: Rgb(166, 227, 161),
    warn: Rgb(249, 226, 175),
    bad: Rgb(243, 139, 168),
};

/// Catppuccin Latte, light.
pub const LATTE: Colors = Colors {
    base: Rgb(239, 241, 245),
    surface: Rgb(204, 208, 218),
    text: Rgb(76, 79, 105),
    accent: Rgb(30, 102, 245),
    muted: Rgb(124, 127, 147),
    good: Rgb(64, 160, 43),
    warn: Rgb(223, 142, 29),
    bad: Rgb(210, 15, 57),
};

/// Gruvbox, dark.
pub const GRUVBOX: Colors = Colors {
    base: Rgb(40, 40, 40),
    surface: Rgb(60, 56, 54),
    text: Rgb(235, 219, 178),
    accent: Rgb(131, 165, 152),
    muted: Rgb(146, 131, 116),
    good: Rgb(184, 187, 38),
    warn: Rgb(250, 189, 47),
    bad: Rgb(251, 73, 52),
};

/// The 16 colors of a console, with the usual values of theirs: they have none of their own.
pub const BASIC16: Colors = Colors {
    base: Rgb(0, 0, 0),
    surface: Rgb(85, 85, 85),
    text: Rgb(255, 255, 255),
    accent: Rgb(0, 205, 205),
    muted: Rgb(170, 170, 170),
    good: Rgb(0, 205, 0),
    warn: Rgb(205, 205, 0),
    bad: Rgb(205, 0, 0),
};

/// The colors of a profile by its key; Mocha with none or one that is not known.
pub fn colors(key: Option<&str>) -> Colors {
    match key {
        Some("latte") => LATTE,
        Some("gruvbox") => GRUVBOX,
        Some("basic16") => BASIC16,
        _ => MOCHA,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_key_gives_its_profile() {
        assert_eq!(colors(Some("mocha")), MOCHA);
        assert_eq!(colors(Some("latte")), LATTE);
        assert_eq!(colors(Some("gruvbox")), GRUVBOX);
        assert_eq!(colors(Some("basic16")), BASIC16);
        assert_eq!(colors(None), MOCHA);
        assert_eq!(colors(Some("neon")), MOCHA);
    }
}
