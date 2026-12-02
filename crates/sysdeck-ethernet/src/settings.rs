//! The rows of the form where how a saved wired profile behaves is edited, and the way
//! between them and the settings of `sysdeck_core::wired_settings`.

use rust_i18n::t;
use sysdeck_core::wired_settings::{
    Invalid, MacMode, Metered, Negotiation, SPEEDS, WakeOnLan, WiredSettings, validate,
};
use sysdeck_panel::{OptionForm, OptionRow};

/// The rows, in the order of the form.
const AUTOCONNECT: usize = 0;
const PRIORITY: usize = 1;
const METERED: usize = 2;
const MAC: usize = 3;
const MTU: usize = 4;
const NEGOTIATION: usize = 5;
const WAKE_ON_LAN: usize = 6;
/// Longest number typed here.
const MAX_DIGITS: usize = 6;

const METERED_CHOICES: [Metered; 3] = [Metered::Unknown, Metered::Yes, Metered::No];
const WAKE_CHOICES: [WakeOnLan; 5] = [
    WakeOnLan::Default,
    WakeOnLan::Ignore,
    WakeOnLan::Off,
    WakeOnLan::Magic,
    WakeOnLan::Any,
];

fn signed(c: char) -> bool {
    c.is_ascii_digit() || c == '-'
}

fn digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// The hardware addresses that can be chosen, with a hand-set one kept at the end.
fn macs(current: &MacMode) -> Vec<MacMode> {
    let mut all = vec![
        MacMode::Default,
        MacMode::Permanent,
        MacMode::Preserve,
        MacMode::Random,
        MacMode::Stable,
    ];
    if matches!(current, MacMode::Fixed(_)) {
        all.push(current.clone());
    }
    all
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

fn mac_name(mac: &MacMode) -> String {
    match mac {
        MacMode::Default => t!("settings_auto").into_owned(),
        MacMode::Permanent => t!("settings_mac_permanent").into_owned(),
        MacMode::Preserve => t!("settings_mac_preserve").into_owned(),
        MacMode::Random => t!("settings_mac_random").into_owned(),
        MacMode::Stable => t!("settings_mac_stable").into_owned(),
        MacMode::Fixed(address) => address.clone(),
    }
}

fn negotiation_name(negotiation: Negotiation) -> String {
    match negotiation {
        Negotiation::Default => t!("settings_auto").into_owned(),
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
        WakeOnLan::Default => t!("settings_auto").into_owned(),
        WakeOnLan::Ignore => t!("settings_wol_ignore").into_owned(),
        WakeOnLan::Off => t!("settings_wol_off").into_owned(),
        WakeOnLan::Magic => t!("settings_wol_magic").into_owned(),
        WakeOnLan::Any => t!("settings_wol_any").into_owned(),
        WakeOnLan::Custom(code) => format!("{code:#x}"),
    }
}

fn metered_name(metered: Metered) -> String {
    match metered {
        Metered::Unknown => t!("settings_auto").into_owned(),
        Metered::Yes => t!("option_on").into_owned(),
        Metered::No => t!("option_off").into_owned(),
    }
}

/// The form for the settings of the profile of `name`.
pub fn form(name: &str, settings: &WiredSettings) -> OptionForm {
    let mac_choices = macs(&settings.mac);
    let negotiation_choices = negotiations();
    let wake_choices = wakes(settings.wake_on_lan);
    OptionForm::new(
        t!("settings_title", name = name),
        vec![
            OptionRow::toggle(t!("settings_autoconnect"), settings.autoconnect),
            OptionRow::text(
                t!("settings_priority"),
                settings.priority.to_string(),
                signed,
                MAX_DIGITS,
                "",
            ),
            OptionRow::choice(
                t!("settings_metered"),
                METERED_CHOICES.iter().map(|m| metered_name(*m)).collect(),
                at(&METERED_CHOICES, &settings.metered),
            ),
            OptionRow::choice(
                t!("settings_mac"),
                mac_choices.iter().map(mac_name).collect(),
                at(&mac_choices, &settings.mac),
            ),
            OptionRow::text(
                t!("settings_mtu"),
                if settings.mtu == 0 {
                    String::new()
                } else {
                    settings.mtu.to_string()
                },
                digit,
                MAX_DIGITS,
                t!("settings_auto"),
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
        ],
    )
}

/// The settings as chosen in the form, starting from `original` for what the form cannot
/// show (a hand-set address or Wake-on-LAN). `Err` has the row to blame and why.
pub fn read(form: &OptionForm, original: &WiredSettings) -> Result<WiredSettings, (usize, String)> {
    let priority = form
        .typed(PRIORITY)
        .parse()
        .map_err(|_| (PRIORITY, t!("settings_bad_priority").into_owned()))?;
    let mtu = if form.typed(MTU).is_empty() {
        0
    } else {
        form.typed(MTU)
            .parse()
            .map_err(|_| (MTU, t!("settings_bad_mtu").into_owned()))?
    };
    let (macs, negotiations, wakes) = (
        macs(&original.mac),
        negotiations(),
        wakes(original.wake_on_lan),
    );
    let settings = WiredSettings {
        autoconnect: form.toggled(AUTOCONNECT),
        priority,
        metered: METERED_CHOICES[form.chosen(METERED).min(METERED_CHOICES.len() - 1)],
        mac: pick(form, &macs, MAC).unwrap_or(MacMode::Default),
        mtu,
        negotiation: pick(form, &negotiations, NEGOTIATION).unwrap_or(Negotiation::Default),
        wake_on_lan: pick(form, &wakes, WAKE_ON_LAN).unwrap_or(WakeOnLan::Default),
    };
    validate(&settings).map_err(|invalid| match invalid {
        Invalid::Priority => (PRIORITY, t!("settings_bad_priority").into_owned()),
        Invalid::Mtu => (MTU, t!("settings_bad_mtu").into_owned()),
        Invalid::Mac => (MAC, t!("settings_bad_address").into_owned()),
        Invalid::Speed => (NEGOTIATION, t!("settings_bad_speed").into_owned()),
    })?;
    Ok(settings)
}

#[cfg(test)]
mod tests;
