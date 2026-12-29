//! The keymap of the machine, as the text that `Kiosk::new` takes.

use xkbcommon::xkb;

use super::Refused;

/// The keymap that `xkbcommon` makes when it is told no names: the layout, variant and options of
/// `XKB_DEFAULT_LAYOUT`, `XKB_DEFAULT_VARIANT` and `XKB_DEFAULT_OPTIONS` if they are set, and `us`
/// if not.
pub fn machine() -> Result<String, Refused> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap =
        xkb::Keymap::new_from_names(&context, "", "", "", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
            .ok_or(Refused::Keymap)?;
    Ok(keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1))
}
