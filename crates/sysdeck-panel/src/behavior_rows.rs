//! The first rows of the form where how a saved profile behaves is edited, which WiFi and
//! wired profiles share: connecting by itself, its priority, whether it is metered and
//! the hardware address shown to the network. A panel puts its own rows after these.

use rust_i18n::t;
use sysdeck_core::behavior::{MacMode, Metered, PRIORITY, is_mac};

use crate::{OptionForm, OptionRow};

/// The rows, in the order of the form.
const AUTOCONNECT: usize = 0;
pub const PRIORITY_ROW: usize = 1;
const METERED: usize = 2;
pub const MAC_ROW: usize = 3;
/// How many rows these are: the panel's own start at this index.
pub const BEHAVIOR_ROWS: usize = 4;
/// Longest number typed for the priority.
const MAX_DIGITS: usize = 5;

const METERED_CHOICES: [Metered; 3] = [Metered::Unknown, Metered::Yes, Metered::No];

/// What these rows say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Behavior {
    pub autoconnect: bool,
    pub priority: i32,
    pub metered: Metered,
    pub mac: MacMode,
}

fn signed(c: char) -> bool {
    c.is_ascii_digit() || c == '-'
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

fn mac_name(mac: &MacMode) -> String {
    match mac {
        MacMode::Default => t!("behavior_auto").into_owned(),
        MacMode::Permanent => t!("behavior_mac_permanent").into_owned(),
        MacMode::Preserve => t!("behavior_mac_preserve").into_owned(),
        MacMode::Random => t!("behavior_mac_random").into_owned(),
        MacMode::Stable => t!("behavior_mac_stable").into_owned(),
        MacMode::Fixed(address) => address.clone(),
    }
}

fn metered_name(metered: Metered) -> String {
    match metered {
        Metered::Unknown => t!("behavior_auto").into_owned(),
        Metered::Yes => t!("option_on").into_owned(),
        Metered::No => t!("option_off").into_owned(),
    }
}

/// The word for "automatic", which a panel uses for its own rows too.
pub fn automatic() -> String {
    t!("behavior_auto").into_owned()
}

/// The shared rows, starting with `behavior`.
pub fn behavior_rows(behavior: &Behavior) -> Vec<OptionRow> {
    let macs = macs(&behavior.mac);
    let at = macs.iter().position(|m| *m == behavior.mac).unwrap_or(0);
    let metered_at = METERED_CHOICES
        .iter()
        .position(|m| *m == behavior.metered)
        .unwrap_or(0);
    vec![
        OptionRow::toggle(t!("behavior_autoconnect"), behavior.autoconnect),
        OptionRow::text(
            t!("behavior_priority"),
            behavior.priority.to_string(),
            signed,
            MAX_DIGITS,
            "",
        ),
        OptionRow::choice(
            t!("behavior_metered"),
            METERED_CHOICES.iter().map(|m| metered_name(*m)).collect(),
            metered_at,
        ),
        OptionRow::choice(t!("behavior_mac"), macs.iter().map(mac_name).collect(), at),
    ]
}

/// What the shared rows say now. `original` is the address the profile had, which the form
/// can only offer back (a hand-set one). `Err` has the row to blame and why.
pub fn read_behavior(form: &OptionForm, original: &MacMode) -> Result<Behavior, (usize, String)> {
    let priority: i32 = form
        .typed(PRIORITY_ROW)
        .parse()
        .ok()
        .filter(|p| PRIORITY.contains(p))
        .ok_or_else(|| (PRIORITY_ROW, t!("behavior_bad_priority").into_owned()))?;
    let mac = macs(original)
        .get(form.chosen(MAC_ROW))
        .cloned()
        .unwrap_or(MacMode::Default);
    if matches!(&mac, MacMode::Fixed(address) if !is_mac(address)) {
        return Err((MAC_ROW, t!("behavior_bad_address").into_owned()));
    }
    Ok(Behavior {
        autoconnect: form.toggled(AUTOCONNECT),
        priority,
        metered: METERED_CHOICES[form.chosen(METERED).min(METERED_CHOICES.len() - 1)],
        mac,
    })
}

#[cfg(test)]
mod tests;
