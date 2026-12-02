//! The rows of the form where how a saved wired profile behaves is edited, and the way
//! between them and the settings of `sysdeck_core::wired_settings`. The first rows are the
//! ones every profile has (`sysdeck_panel::behavior_rows`); these are the wired ones.

use rust_i18n::t;
use sysdeck_core::wired_settings::{
    Invalid, Negotiation, SPEEDS, WakeOnLan, WiredSettings, validate,
};
use sysdeck_panel::{
    BEHAVIOR_ROWS, Behavior, MAC_ROW, OptionForm, OptionRow, PRIORITY_ROW, automatic,
    behavior_rows, read_behavior,
};

/// The wired rows, after the shared ones.
const MTU: usize = BEHAVIOR_ROWS;
const NEGOTIATION: usize = BEHAVIOR_ROWS + 1;
const WAKE_ON_LAN: usize = BEHAVIOR_ROWS + 2;
/// Longest number typed for the MTU.
const MAX_DIGITS: usize = 6;

const WAKE_CHOICES: [WakeOnLan; 5] = [
    WakeOnLan::Default,
    WakeOnLan::Ignore,
    WakeOnLan::Off,
    WakeOnLan::Magic,
    WakeOnLan::Any,
];

fn digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// Every way of settling the link that can be chosen.
fn negotiations() -> Vec<Negotiation> {
    let mut all = vec![Negotiation::Default, Negotiation::Auto];
    for speed in SPEEDS {
        for full_duplex in [true, false] {
            all.push(Negotiation::Fixed { speed, full_duplex });
        }
    }
    all
}

/// The Wake-on-LAN settings that can be chosen, with a combination set by hand kept.
fn wakes(current: WakeOnLan) -> Vec<WakeOnLan> {
    let mut all = WAKE_CHOICES.to_vec();
    if matches!(current, WakeOnLan::Custom(_)) {
        all.push(current);
    }
    all
}

/// The choice made in a row.
fn pick<T: Clone>(form: &OptionForm, all: &[T], row: usize) -> Option<T> {
    all.get(form.chosen(row)).cloned()
}

fn at<T: PartialEq>(all: &[T], wanted: &T) -> usize {
    all.iter().position(|c| c == wanted).unwrap_or(0)
}

fn negotiation_name(negotiation: Negotiation) -> String {
    match negotiation {
        Negotiation::Default => automatic(),
        Negotiation::Auto => t!("settings_negotiate").into_owned(),
        Negotiation::Fixed { speed, full_duplex } => {
            let duplex = if full_duplex {
                t!("settings_full")
            } else {
                t!("settings_half")
            };
            format!("{speed} Mbit/s {duplex}")
        }
    }
}

fn wake_name(wake: WakeOnLan) -> String {
    match wake {
        WakeOnLan::Default => automatic(),
        WakeOnLan::Ignore => t!("settings_wol_ignore").into_owned(),
        WakeOnLan::Off => t!("settings_wol_off").into_owned(),
        WakeOnLan::Magic => t!("settings_wol_magic").into_owned(),
        WakeOnLan::Any => t!("settings_wol_any").into_owned(),
        WakeOnLan::Custom(code) => format!("{code:#x}"),
    }
}

/// The form for the settings of the profile of `name`.
pub fn form(name: &str, settings: &WiredSettings) -> OptionForm {
    let negotiation_choices = negotiations();
    let wake_choices = wakes(settings.wake_on_lan);
    let mut rows = behavior_rows(&Behavior {
        autoconnect: settings.autoconnect,
        priority: settings.priority,
        metered: settings.metered,
        mac: settings.mac.clone(),
    });
    rows.extend([
        OptionRow::text(
            t!("settings_mtu"),
            if settings.mtu == 0 {
                String::new()
            } else {
                settings.mtu.to_string()
            },
            digit,
            MAX_DIGITS,
            automatic(),
        ),
        OptionRow::choice(
            t!("settings_link"),
            negotiation_choices
                .iter()
                .map(|n| negotiation_name(*n))
                .collect(),
            at(&negotiation_choices, &settings.negotiation),
        ),
        OptionRow::choice(
            t!("settings_wol"),
            wake_choices.iter().map(|w| wake_name(*w)).collect(),
            at(&wake_choices, &settings.wake_on_lan),
        ),
    ]);
    OptionForm::new(t!("settings_title", name = name), rows)
}

/// The settings as chosen in the form, starting from `original` for what the form cannot
/// show (a hand-set address or Wake-on-LAN). `Err` has the row to blame and why.
pub fn read(form: &OptionForm, original: &WiredSettings) -> Result<WiredSettings, (usize, String)> {
    let shared = read_behavior(form, &original.mac)?;
    let mtu = if form.typed(MTU).is_empty() {
        0
    } else {
        form.typed(MTU)
            .parse()
            .map_err(|_| (MTU, t!("settings_bad_mtu").into_owned()))?
    };
    let settings = WiredSettings {
        autoconnect: shared.autoconnect,
        priority: shared.priority,
        metered: shared.metered,
        mac: shared.mac,
        mtu,
        negotiation: pick(form, &negotiations(), NEGOTIATION).unwrap_or(Negotiation::Default),
        wake_on_lan: pick(form, &wakes(original.wake_on_lan), WAKE_ON_LAN)
            .unwrap_or(WakeOnLan::Default),
    };
    validate(&settings).map_err(|invalid| match invalid {
        Invalid::Mtu => (MTU, t!("settings_bad_mtu").into_owned()),
        Invalid::Speed => (NEGOTIATION, t!("settings_bad_speed").into_owned()),
        // The shared rows were checked above; a priority or address that still fails is
        // blamed on its own row.
        Invalid::Priority => (PRIORITY_ROW, t!("settings_bad_priority").into_owned()),
        Invalid::Mac => (MAC_ROW, t!("settings_bad_address").into_owned()),
    })?;
    Ok(settings)
}

#[cfg(test)]
mod tests;
