//! The four parts of the panel and what each key asks in them.

use crossterm::event::KeyCode;

use crate::{bus::Choice, commands::Change, job::Snapshot};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Loader,
    /// The firmware's own boot entries (UEFI only).
    Firmware,
    Kernel,
    /// Secure Boot (UEFI only).
    Secure,
}

impl Tab {
    pub fn all(uefi: bool) -> &'static [Tab] {
        if uefi {
            &[Tab::Loader, Tab::Firmware, Tab::Kernel, Tab::Secure]
        } else {
            &[Tab::Loader, Tab::Kernel]
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Tab::Loader => "tab.loader",
            Tab::Firmware => "tab.firmware",
            Tab::Kernel => "tab.kernel",
            Tab::Secure => "tab.secure",
        }
    }
}

/// Something that has to be typed before there is a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    Timeout,
    FirmwareTimeout,
    Delete(u16),
    Parameter,
    Sign,
    OwnerKey,
}

impl Question {
    /// The change that what was typed asks for.
    pub fn change(self, text: String) -> Change {
        match self {
            Question::Timeout => Change::Timeout(text),
            Question::FirmwareTimeout => Change::EfiTimeout(text),
            Question::Delete(number) => Change::EfiDelete(number, text),
            Question::Parameter => Change::AddParameter(text),
            Question::Sign => Change::Sign(text),
            Question::OwnerKey => Change::OwnerKey(text),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Question::Timeout | Question::FirmwareTimeout => "ask_timeout",
            Question::Delete(_) => "ask_delete",
            Question::Parameter => "ask_parameter",
            Question::Sign => "ask_sign",
            Question::OwnerKey => "ask_owner_key",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    /// A choice for the next boot, asked of logind.
    Next(Choice),
    /// A change the user makes with a command.
    Change(Change),
    Type(Question),
}

pub fn is_grub(data: &Snapshot) -> bool {
    data.firmware.loader.as_deref() == Some("GRUB")
}

/// The entries of the loader: GRUB's from its file, the others as logind lists them.
pub fn loader_entries(data: &Snapshot) -> &[String] {
    if is_grub(data) {
        &data.firmware.grub_entries
    } else {
        data.next.as_ref().map_or(&[], |n| &n.entries)
    }
}

/// The entries the firmware tries, in order: the one being prepared, or its own. Only these
/// are ever written back, so reordering never adds an entry to the boot order.
pub fn ordered(data: &Snapshot, order: Option<&[u16]>) -> Vec<u16> {
    let menu = &data.firmware.menu;
    match order {
        Some(order) => order.to_vec(),
        None => menu
            .entries
            .iter()
            .map(|e| e.number)
            .filter(|n| menu.order.contains(n))
            .collect(),
    }
}

/// The firmware's entries as shown: those in the boot order, then the rest.
pub fn numbers(data: &Snapshot, order: Option<&[u16]>) -> Vec<u16> {
    let menu = &data.firmware.menu;
    let rest = menu.entries.iter().map(|e| e.number);
    let mut numbers = ordered(data, order);
    numbers.extend(rest.filter(|n| !menu.order.contains(n)));
    numbers
}

fn loader_key(code: KeyCode, data: &Snapshot, cursor: usize) -> Act {
    let entry = loader_entries(data).get(cursor).cloned();
    let change =
        |make: fn(String) -> Change| entry.clone().map_or(Act::Nothing, |e| Act::Change(make(e)));
    match code {
        KeyCode::Enter if is_grub(data) => change(Change::GrubOnce),
        KeyCode::Enter => entry.map_or(Act::Nothing, |e| Act::Next(Choice::Entry(e))),
        KeyCode::Char('d') if is_grub(data) => change(Change::GrubDefault),
        KeyCode::Char('d') => change(Change::Default),
        KeyCode::Char('f') => Act::Next(Choice::FirmwareSetup),
        KeyCode::Char('c') => Act::Next(Choice::Nothing),
        KeyCode::Char('u') => Act::Change(Change::ClearDefault),
        KeyCode::Char('t') => Act::Type(Question::Timeout),
        KeyCode::Char('e') => Act::Change(Change::Edit),
        _ => Act::Nothing,
    }
}

fn firmware_key(code: KeyCode, data: &Snapshot, cursor: usize, order: Option<&[u16]>) -> Act {
    let menu = &data.firmware.menu;
    match code {
        KeyCode::Char('c') => return Act::Change(Change::EfiClearNext),
        KeyCode::Char('t') => return Act::Type(Question::FirmwareTimeout),
        KeyCode::Char('w') => {
            return order.map_or(Act::Nothing, |o| Act::Change(Change::EfiOrder(o.to_vec())));
        }
        _ => {}
    }
    let number = numbers(data, order).get(cursor).copied();
    let entry = number.and_then(|n| menu.entries.iter().find(|e| e.number == n));
    let Some(entry) = entry else {
        return Act::Nothing;
    };
    match code {
        KeyCode::Enter => Act::Change(Change::EfiNext(entry.number)),
        KeyCode::Char('a') => Act::Change(Change::EfiActive(entry.number, !entry.active)),
        KeyCode::Char('x') => Act::Type(Question::Delete(entry.number)),
        _ => Act::Nothing,
    }
}

fn kernel_key(code: KeyCode, data: &Snapshot, cursor: usize) -> Act {
    match code {
        KeyCode::Char('a') => Act::Type(Question::Parameter),
        KeyCode::Char('x') => data
            .firmware
            .parameters
            .get(cursor)
            .map_or(Act::Nothing, |word| {
                Act::Change(Change::RemoveParameter(word.clone()))
            }),
        KeyCode::Char('e') => Act::Change(Change::Edit),
        _ => Act::Nothing,
    }
}

fn secure_key(code: KeyCode) -> Act {
    match code {
        KeyCode::Char('s') => Act::Change(Change::SecureStatus),
        KeyCode::Char('v') => Act::Change(Change::SecureVerify),
        KeyCode::Char('n') => Act::Change(Change::CreateKeys),
        KeyCode::Char('E') => Act::Change(Change::EnrollKeys),
        KeyCode::Char('g') => Act::Type(Question::Sign),
        KeyCode::Char('m') => Act::Type(Question::OwnerKey),
        _ => Act::Nothing,
    }
}

pub fn key(tab: Tab, code: KeyCode, data: &Snapshot, cursor: usize, order: Option<&[u16]>) -> Act {
    match tab {
        Tab::Loader => loader_key(code, data, cursor),
        Tab::Firmware => firmware_key(code, data, cursor, order),
        Tab::Kernel => kernel_key(code, data, cursor),
        Tab::Secure => secure_key(code),
    }
}
