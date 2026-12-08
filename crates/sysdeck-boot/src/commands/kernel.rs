//! The kernel command line. Where the file is edited with `sed`, a copy is left beside it.

use super::{Refusal, Written, warned};
use crate::read::Parameters;

const MAX_PARAMETER: usize = 128;
/// Without these a machine does not find its system.
const ESSENTIAL: [&str; 3] = ["root", "init", "initrd"];

/// A parameter made of characters that mean nothing to a shell, nor to the delimiter of `sed`.
fn check(word: &str) -> Result<(), Refusal> {
    let starts = word.starts_with(|c: char| c.is_ascii_alphanumeric());
    let plain = word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_.,:=/@+".contains(c));
    (starts && plain && word.len() <= MAX_PARAMETER)
        .then_some(())
        .ok_or(Refusal::Parameter)
}

/// The word as an extended regular expression that matches only itself.
fn literal(word: &str) -> String {
    word.replace('.', "\\.").replace('+', "\\+")
}

fn sed(script: String, file: &str, then: &str) -> Written {
    warned(
        format!("sudo sed -i.sysdeck.bak -E '{script}' {file} && {then}"),
        "warn.parameter",
    )
}

pub fn add(word: &str, tool: Parameters) -> Written {
    check(word)?;
    match tool {
        Parameters::Grubby => warned(
            format!("sudo grubby --update-kernel=ALL --args={word}"),
            "warn.parameter",
        ),
        Parameters::GrubDefault(regenerate) => sed(
            format!("/^GRUB_CMDLINE_LINUX=/ s#\"[[:space:]]*$# {word}\"#"),
            "/etc/default/grub",
            regenerate,
        ),
        Parameters::CmdlineFile => sed(
            format!("1 s#$# {word}#"),
            "/etc/kernel/cmdline",
            "sudo kernel-install add-all",
        ),
        Parameters::Unknown => Err(Refusal::NoWay),
    }
}

pub fn remove(word: &str, tool: Parameters) -> Written {
    check(word)?;
    let name = word.split('=').next().unwrap_or(word);
    if ESSENTIAL.contains(&name) {
        return Err(Refusal::Essential);
    }
    let word_re = literal(word);
    match tool {
        Parameters::Grubby => warned(
            format!("sudo grubby --update-kernel=ALL --remove-args={word}"),
            "warn.parameter",
        ),
        Parameters::GrubDefault(regenerate) => sed(
            format!("/^GRUB_CMDLINE_LINUX(_DEFAULT)?=/ s#([\" ]){word_re}([\" ])#\\1\\2#"),
            "/etc/default/grub",
            regenerate,
        ),
        Parameters::CmdlineFile => sed(
            format!("1 s#(^| ){word_re}( |$)#\\1\\2#"),
            "/etc/kernel/cmdline",
            "sudo kernel-install add-all",
        ),
        Parameters::Unknown => Err(Refusal::NoWay),
    }
}
