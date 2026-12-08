//! The firmware's boot entries, changed with `efibootmgr`. Only numbers go into a command.

use super::{Change, Refusal, Written, plain, seconds, warned};
use crate::efi::Menu;

fn known(menu: &Menu, number: u16) -> Result<(), Refusal> {
    menu.entries
        .iter()
        .any(|e| e.number == number)
        .then_some(())
        .ok_or(Refusal::Entry)
}

pub fn command(change: &Change, menu: &Menu) -> Written {
    match change {
        Change::EfiNext(number) => {
            known(menu, *number)?;
            plain(format!("sudo efibootmgr -n {number:04X}"))
        }
        Change::EfiClearNext if menu.next.is_some() => plain("sudo efibootmgr -N"),
        Change::EfiClearNext => Err(Refusal::NoNext),
        Change::EfiOrder(order) if !order.is_empty() => {
            for number in order {
                known(menu, *number)?;
            }
            let list: Vec<_> = order.iter().map(|n| format!("{n:04X}")).collect();
            warned(format!("sudo efibootmgr -o {}", list.join(",")), "warn.efi")
        }
        Change::EfiActive(number, on) => {
            known(menu, *number)?;
            let flag = if *on { "-a" } else { "-A" };
            warned(
                format!("sudo efibootmgr -b {number:04X} {flag}"),
                "warn.efi",
            )
        }
        Change::EfiDelete(number, typed) => {
            known(menu, *number)?;
            if menu.current == Some(*number) {
                return Err(Refusal::Current);
            }
            if !typed.eq_ignore_ascii_case(&format!("{number:04X}")) {
                return Err(Refusal::Mistyped);
            }
            warned(format!("sudo efibootmgr -b {number:04X} -B"), "warn.efi")
        }
        Change::EfiTimeout(text) => {
            seconds(text).and_then(|s| plain(format!("sudo efibootmgr -t {s}")))
        }
        _ => Err(Refusal::Entry),
    }
}
