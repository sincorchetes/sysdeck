//! The colors: those of the profile the user chose in the settings of sysdeck.

use ratatui::style::Color as Named;
use sysdeck_canvas::Color;
use sysdeck_core::config::Store;
use sysdeck_panel::palette::Profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub surface: Color,
    pub text: Color,
    pub accent: Color,
    pub muted: Color,
    pub bad: Color,
}

/// Read again for each notice, so a change in the settings needs nothing restarted.
pub fn current() -> Look {
    let chosen = Store::of_user().and_then(|store| store.load().config.profile);
    of(chosen.as_deref())
}

/// The look of a profile by its key; the usual one with none or one that is not known.
pub fn of(profile: Option<&str>) -> Look {
    let colors = profile
        .and_then(Profile::from_key)
        .unwrap_or_default()
        .colors();
    Look {
        surface: pixel(colors.surface),
        text: pixel(colors.text),
        accent: pixel(colors.accent),
        muted: pixel(colors.muted),
        bad: pixel(colors.bad),
    }
}

/// The 16 colors of a terminal have no values of their own: these are the usual ones.
fn pixel(color: Named) -> Color {
    let (red, green, blue) = match color {
        Named::Rgb(red, green, blue) => (red, green, blue),
        Named::Black => (0, 0, 0),
        Named::DarkGray => (85, 85, 85),
        Named::Gray => (170, 170, 170),
        Named::Red => (205, 0, 0),
        Named::Green => (0, 205, 0),
        Named::Yellow => (205, 205, 0),
        Named::Cyan => (0, 205, 205),
        _ => (255, 255, 255),
    };
    Color::rgb(red, green, blue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_profile_gives_its_colors() {
        assert_eq!(of(Some("gruvbox")).surface, Color::rgb(60, 56, 54));
        assert_eq!(of(Some("latte")).accent, Color::rgb(30, 102, 245));
        assert_eq!(of(None).surface, Color::rgb(49, 50, 68));
        assert_eq!(of(Some("nothing")), of(None));
    }

    #[test]
    fn each_named_color_has_its_own_value() {
        assert_eq!(pixel(Named::Black), Color::rgb(0, 0, 0));
        assert_eq!(pixel(Named::Green), Color::rgb(0, 205, 0));
        assert_eq!(pixel(Named::Yellow), Color::rgb(205, 205, 0));
    }

    #[test]
    fn the_colors_of_a_console_have_values() {
        let basic = of(Some("basic16"));
        assert_eq!(basic.surface, Color::rgb(85, 85, 85));
        assert_eq!(basic.text, Color::rgb(255, 255, 255));
        assert_eq!(basic.accent, Color::rgb(0, 205, 205));
        assert_eq!(basic.muted, Color::rgb(170, 170, 170));
        assert_eq!(basic.bad, Color::rgb(205, 0, 0));
    }
}
