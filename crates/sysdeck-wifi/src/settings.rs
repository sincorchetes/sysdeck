//! The rows of the form where how a saved network behaves is edited, and the way between
//! them and the settings of `sysdeck_core::wifi_settings`. The first rows are the ones
//! every profile has (`sysdeck_panel::behavior_rows`); these are the WiFi ones.

use rust_i18n::t;
use sysdeck_core::wifi_settings::{Band, Invalid, PowerSave, WifiSettings, validate};
use sysdeck_panel::{
    BEHAVIOR_ROWS, Behavior, MAC_ROW, OptionForm, OptionRow, PRIORITY_ROW, automatic,
    behavior_rows, read_behavior,
};

/// The WiFi rows, after the shared ones.
const BSSID: usize = BEHAVIOR_ROWS;
const BAND: usize = BEHAVIOR_ROWS + 1;
const POWER: usize = BEHAVIOR_ROWS + 2;
/// Longest hardware address typed: six pairs and five colons.
const MAX_ADDRESS: usize = 17;

const BANDS: [Band; 3] = [Band::Any, Band::A, Band::Bg];
const POWERS: [PowerSave; 4] = [
    PowerSave::Default,
    PowerSave::Ignore,
    PowerSave::Disable,
    PowerSave::Enable,
];

fn address(c: char) -> bool {
    c.is_ascii_hexdigit() || c == ':'
}

fn band_name(band: Band) -> String {
    match band {
        Band::Any => t!("settings_any").into_owned(),
        Band::A => "5 GHz".into(),
        Band::Bg => "2.4 GHz".into(),
    }
}

fn power_name(power: PowerSave) -> String {
    match power {
        PowerSave::Default => automatic(),
        PowerSave::Ignore => t!("settings_power_ignore").into_owned(),
        PowerSave::Disable => t!("settings_power_disable").into_owned(),
        PowerSave::Enable => t!("settings_power_enable").into_owned(),
    }
}

fn at<T: PartialEq>(all: &[T], wanted: &T) -> usize {
    all.iter().position(|c| c == wanted).unwrap_or(0)
}

/// The form for the settings of the profile of `name`.
pub fn form(name: &str, settings: &WifiSettings) -> OptionForm {
    let mut rows = behavior_rows(&Behavior {
        autoconnect: settings.autoconnect,
        priority: settings.priority,
        metered: settings.metered,
        mac: settings.mac.clone(),
    });
    rows.extend([
        OptionRow::text(
            t!("settings_bssid"),
            settings.bssid.clone(),
            address,
            MAX_ADDRESS,
            t!("settings_any"),
        ),
        OptionRow::choice(
            t!("settings_band"),
            BANDS.iter().map(|b| band_name(*b)).collect(),
            at(&BANDS, &settings.band),
        ),
        OptionRow::choice(
            t!("settings_power"),
            POWERS.iter().map(|p| power_name(*p)).collect(),
            at(&POWERS, &settings.power_save),
        ),
    ]);
    OptionForm::new(t!("settings_title", name = name), rows)
}

/// The settings as chosen in the form, starting from `original` for what the form can only
/// offer back (a hand-set hardware address). `Err` has the row to blame and why.
pub fn read(form: &OptionForm, original: &WifiSettings) -> Result<WifiSettings, (usize, String)> {
    let shared = read_behavior(form, &original.mac)?;
    let settings = WifiSettings {
        autoconnect: shared.autoconnect,
        priority: shared.priority,
        metered: shared.metered,
        mac: shared.mac,
        bssid: form.typed(BSSID).to_owned(),
        band: BANDS[form.chosen(BAND).min(BANDS.len() - 1)],
        power_save: POWERS[form.chosen(POWER).min(POWERS.len() - 1)],
    };
    validate(&settings).map_err(|invalid| match invalid {
        Invalid::Bssid => (BSSID, t!("settings_bad_address").into_owned()),
        // The shared rows were checked above.
        Invalid::Priority => (PRIORITY_ROW, t!("settings_bad_priority").into_owned()),
        Invalid::Mac => (MAC_ROW, t!("settings_bad_address").into_owned()),
    })?;
    Ok(settings)
}

#[cfg(test)]
mod tests;
