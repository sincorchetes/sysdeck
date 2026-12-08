//! The lines each part of the panel lists.

use rust_i18n::t;

use crate::{
    job::Snapshot,
    tabs::{Tab, is_grub, loader_entries, numbers},
};

fn marked(text: String, marks: &[(bool, &str)]) -> String {
    marks
        .iter()
        .filter(|(on, _)| *on)
        .fold(text, |text, (_, key)| format!("{text}  {}", t!(*key)))
}

fn loader(data: &Snapshot) -> Vec<String> {
    loader_entries(data)
        .iter()
        .map(|entry| {
            let running = data.firmware.booted.as_ref() == Some(entry);
            marked(entry.clone(), &[(running, "booted")])
        })
        .collect()
}

fn firmware(data: &Snapshot, order: Option<&[u16]>) -> Vec<String> {
    let menu = &data.firmware.menu;
    numbers(data, order)
        .into_iter()
        .filter_map(|n| menu.entries.iter().find(|e| e.number == n))
        .map(|entry| {
            let number = Some(entry.number);
            marked(
                format!("{:04X}  {}", entry.number, entry.title),
                &[
                    (menu.current == number, "booted"),
                    (menu.next == number, "mark_next"),
                    (!entry.active, "mark_off"),
                    (!menu.order.contains(&entry.number), "mark_unordered"),
                ],
            )
        })
        .collect()
}

fn secure(data: &Snapshot) -> Vec<String> {
    let firmware = &data.firmware;
    let keys = &firmware.keys;
    let have = |on: bool| if on { t!("yes") } else { t!("no") };
    [
        t!("keys_count.platform", count = keys.platform),
        t!("keys_count.exchange", count = keys.exchange),
        t!("keys_count.allowed", count = keys.allowed),
        t!("keys_count.forbidden", count = keys.forbidden),
        t!("keys_count.owner_list", there = have(keys.owner_list)),
        t!("tool", name = "sbctl", there = have(firmware.sbctl)),
        t!("tool", name = "mokutil", there = have(firmware.mokutil)),
    ]
    .into_iter()
    .map(|line| line.into_owned())
    .collect()
}

/// Why a list is empty.
pub fn empty(tab: Tab, data: &Snapshot) -> &'static str {
    match tab {
        Tab::Loader if is_grub(data) => "no_grub_entries",
        Tab::Loader => "no_entries",
        _ => "nothing",
    }
}

pub fn of(tab: Tab, data: &Snapshot, order: Option<&[u16]>) -> Vec<String> {
    match tab {
        Tab::Loader => loader(data),
        Tab::Firmware => firmware(data, order),
        Tab::Kernel => data.firmware.parameters.clone(),
        Tab::Secure => secure(data),
    }
}
