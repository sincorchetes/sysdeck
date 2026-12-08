//! The forms that make a VLAN, a bridge or a bond, and the change each stands for.

use rust_i18n::t;
use sysdeck_core::netplan::{BOND_MODES, Change, Interface, MAX_MEMBERS, Section};
use sysdeck_panel::{OptionForm, OptionRow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Making {
    Vlan,
    Bridge,
    Bond,
}

const NAME: usize = 0;

/// Physical interfaces nothing is built on, which can join a bridge or a bond.
fn free(all: &[Interface]) -> Vec<String> {
    all.iter()
        .filter(|i| i.section == Section::Ethernet)
        .filter(|i| !all.iter().any(|other| other.over.contains(&i.name)))
        .map(|i| i.name.clone())
        .take(MAX_MEMBERS)
        .collect()
}

fn links(all: &[Interface]) -> Vec<String> {
    all.iter()
        .filter(|i| i.section != Section::Vlan)
        .map(|i| i.name.clone())
        .collect()
}

fn name_row() -> OptionRow {
    let allowed = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    OptionRow::text(t!("netplan.name"), "", allowed, 15, "")
}

/// `None` when there is no interface to build it on.
pub fn form(making: Making, all: &[Interface]) -> Option<OptionForm> {
    let mut rows = vec![name_row()];
    let title = match making {
        Making::Vlan => {
            let links = links(all);
            if links.is_empty() {
                return None;
            }
            rows.push(OptionRow::choice(t!("netplan.over"), links, 0));
            let digits = |c: char| c.is_ascii_digit();
            rows.push(OptionRow::text(
                t!("netplan.vlan_id"),
                "",
                digits,
                4,
                "1-4094",
            ));
            t!("netplan.new_vlan")
        }
        Making::Bridge | Making::Bond => {
            let free = free(all);
            if free.is_empty() {
                return None;
            }
            if making == Making::Bond {
                let modes = BOND_MODES.map(str::to_owned).to_vec();
                rows.push(OptionRow::choice(t!("netplan.mode"), modes, 1));
            }
            rows.extend(free.into_iter().map(|name| OptionRow::toggle(name, false)));
            if making == Making::Bond {
                t!("netplan.new_bond")
            } else {
                t!("netplan.new_bridge")
            }
        }
    };
    Some(OptionForm::new(title, rows))
}

/// The change the form asks for, checked the way the service will check it.
pub fn change(making: Making, form: &OptionForm, all: &[Interface]) -> Option<Change> {
    let name = form.typed(NAME).to_owned();
    if all.iter().any(|i| i.name == name) {
        return None;
    }
    let members = |first: usize| -> Vec<String> {
        free(all)
            .into_iter()
            .enumerate()
            .filter(|(at, _)| form.toggled(first + at))
            .map(|(_, name)| name)
            .collect()
    };
    let change = match making {
        Making::Vlan => Change::AddVlan {
            name,
            link: links(all).get(form.chosen(1))?.clone(),
            id: form.typed(2).parse().ok()?,
        },
        Making::Bridge => Change::AddBridge {
            name,
            members: members(1),
        },
        Making::Bond => Change::AddBond {
            name,
            mode: (*BOND_MODES.get(form.chosen(1))?).to_owned(),
            members: members(2),
        },
    };
    let (verb, words) = change.encode();
    Change::decode(verb, &words)
}
