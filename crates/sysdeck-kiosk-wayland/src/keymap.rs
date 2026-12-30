//! The keymap of the machine, as the text that `Kiosk::new` takes.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use xkbcommon::xkb;

use super::Refused;

/// The keymap that `xkbcommon` makes when it is told no names: the layout, variant and options of
/// `XKB_DEFAULT_LAYOUT`, `XKB_DEFAULT_VARIANT` and `XKB_DEFAULT_OPTIONS` if they are set, and `us`
/// if not.
///
/// It is made from the files of the system only. The places `xkbcommon` looks in by default
/// begin with `$XDG_CONFIG_HOME/xkb`, `$HOME/.config/xkb` and `$HOME/.xkb`, and the home of the
/// kiosk is the folder of the greeter, which the user of the greeter writes: rules put there would
/// be read by the parser of the library, in the process that holds the card and the keyboards
/// (finding A-40 of the audit of 2026-12-29). So the context has no default places, and is given
/// those of the defaults that are not in either home: the files of the system, wherever the
/// library was built to find them.
pub fn machine() -> Result<String, Refused> {
    let defaults = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let mut context = xkb::Context::new(xkb::CONTEXT_NO_DEFAULT_INCLUDES);
    let homes = homes(
        std::env::var_os("HOME"),
        std::env::var_os("XDG_CONFIG_HOME"),
    );
    for place in of_the_system(defaults.include_paths(), &homes) {
        context.include_path_append(&place);
    }
    let keymap =
        xkb::Keymap::new_from_names(&context, "", "", "", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .ok_or(Refused::Keymap)?;
    Ok(keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1))
}

/// The homes whose files are the user's: `$HOME` and `$XDG_CONFIG_HOME`, when they are paths.
fn homes(home: Option<OsString>, config: Option<OsString>) -> Vec<PathBuf> {
    [home, config]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .collect()
}

/// The places that are in no home.
fn of_the_system<'a>(places: impl Iterator<Item = &'a Path>, homes: &[PathBuf]) -> Vec<PathBuf> {
    places
        .filter(|place| !homes.iter().any(|home| place.starts_with(home)))
        .map(Path::to_path_buf)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_in_a_home_are_left_out_and_those_of_the_system_kept() {
        let homes = homes(
            Some("/var/lib/sysdeck-greeter".into()),
            Some("/var/lib/sysdeck-greeter/.config".into()),
        );
        let places = [
            Path::new("/var/lib/sysdeck-greeter/.config/xkb"),
            Path::new("/var/lib/sysdeck-greeter/.xkb"),
            Path::new("/usr/share/X11/xkb"),
            Path::new("/nix/store/abc-xkeyboard-config/share/X11/xkb"),
        ];
        assert_eq!(
            of_the_system(places.into_iter(), &homes),
            [
                PathBuf::from("/usr/share/X11/xkb"),
                PathBuf::from("/nix/store/abc-xkeyboard-config/share/X11/xkb")
            ]
        );
    }

    #[test]
    fn a_home_that_is_not_a_path_or_not_there_leaves_nothing_out() {
        assert!(homes(None, Some("relative".into())).is_empty());
        let places = [Path::new("/usr/share/X11/xkb")];
        assert_eq!(of_the_system(places.into_iter(), &[]).len(), 1);
    }

    #[test]
    fn the_keymap_of_the_machine_is_made_from_the_files_of_the_system() {
        // Where the build has the files of the system, as every machine that runs the kiosk has.
        let keymap = machine().expect("a keymap from the files of the system");
        assert!(keymap.contains("xkb_keymap"));
    }
}
