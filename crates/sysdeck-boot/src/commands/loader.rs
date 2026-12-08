//! systemd-boot and GRUB.

use super::{Change, Command, Refusal, Written, plain, seconds, warned};
use crate::read::Firmware;

/// An id that means nothing to a shell, so it can be written as it is.
fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+@".contains(c))
}

fn systemd_boot(firmware: &Firmware) -> bool {
    firmware
        .loader
        .as_deref()
        .is_some_and(|l| l.starts_with("systemd-boot"))
}

/// A title of GRUB's menu goes between single quotes, where only a quote means something.
fn grub(firmware: &Firmware, verb: &str, title: &str) -> Written {
    if systemd_boot(firmware) || firmware.grub_command.is_none() {
        return Err(Refusal::NotGrub);
    }
    let safe = !title.is_empty()
        && !title.starts_with('-')
        && !title.chars().any(|c| c == '\'' || c.is_control());
    if !safe {
        return Err(Refusal::Entry);
    }
    let prefix = if firmware.grub2 { "grub2" } else { "grub" };
    warned(format!("sudo {prefix}-{verb} '{title}'"), "warn.grub_saved")
}

fn edit(firmware: &Firmware) -> Written {
    if systemd_boot(firmware) {
        return match firmware.tool {
            crate::read::Parameters::CmdlineFile => Ok(Command {
                line: "sudoedit /etc/kernel/cmdline && sudo kernel-install add-all".to_owned(),
                warning: Some("warn.parameter"),
            }),
            _ => Err(Refusal::NoWay),
        };
    }
    let regenerate = firmware.grub_command.ok_or(Refusal::NoWay)?;
    warned(
        format!("sudoedit /etc/default/grub && {regenerate}"),
        "warn.parameter",
    )
}

pub fn command(change: &Change, firmware: &Firmware) -> Written {
    match change {
        Change::Edit => return edit(firmware),
        Change::GrubOnce(title) => return grub(firmware, "reboot", title),
        Change::GrubDefault(title) => return grub(firmware, "set-default", title),
        _ => {}
    }
    if !systemd_boot(firmware) {
        return Err(Refusal::NotSystemdBoot);
    }
    match change {
        Change::Default(id) if plain_id(id) => plain(format!("sudo bootctl set-default {id}")),
        Change::ClearDefault if firmware.default.is_some() => {
            plain("sudo bootctl set-default \"\"")
        }
        Change::ClearDefault => Err(Refusal::NoDefault),
        Change::Timeout(text) => {
            seconds(text).and_then(|s| plain(format!("sudo bootctl set-timeout {s}")))
        }
        _ => Err(Refusal::Entry),
    }
}
