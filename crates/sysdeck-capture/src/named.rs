//! Which screen a name is. What the user chose is pinned by the name it was shown with, not by
//! its place in a list: a list made before a screen came or went puts another screen in that
//! place (audit of 2026-12-30, S-03).

use std::error::Error;

use crate::Screen;

/// The place in `screens` of the one screen named `name`. A name that no screen has (it is
/// gone), that two have, or that is empty (the compositor said none) is an error: no screen is
/// taken for another.
pub fn screen_named(screens: &[Screen], name: &str) -> Result<usize, Box<dyn Error>> {
    if name.is_empty() {
        return Err("the screen that was chosen has no name".into());
    }
    let mut found = screens
        .iter()
        .enumerate()
        .filter(|(_, screen)| screen.name == name);
    match (found.next(), found.next()) {
        (Some((index, _)), None) => Ok(index),
        (None, _) => Err("the screen that was chosen is not there any more".into()),
        (Some(_), Some(_)) => Err("two screens have the name of the one that was chosen".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str) -> Screen {
        Screen {
            name: name.to_owned(),
            position: (0, 0),
            size: (800, 600),
        }
    }

    #[test]
    fn the_screen_is_found_by_its_name_wherever_it_is_now() {
        let now = [screen("HDMI-A-1"), screen("DP-1")];
        assert_eq!(screen_named(&now, "DP-1").unwrap(), 1);
        assert_eq!(screen_named(&now, "HDMI-A-1").unwrap(), 0);
        // The first screen went: the second is in its place now, and is still found by name.
        assert_eq!(screen_named(&now[1..], "DP-1").unwrap(), 0);
    }

    #[test]
    fn a_screen_that_is_gone_twice_named_or_unnamed_is_no_screen() {
        let now = [screen("DP-1"), screen("DP-1"), screen("")];
        assert!(screen_named(&now[..1], "HDMI-A-1").is_err());
        assert!(screen_named(&now, "DP-1").is_err());
        assert!(screen_named(&now, "").is_err());
        assert!(screen_named(&[], "DP-1").is_err());
    }
}
