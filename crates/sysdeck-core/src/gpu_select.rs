//! Which graphics card a program is started on.
//!
//! A machine can have several cards (an integrated one and a discrete one, or two discrete
//! ones) and the programs ask the drivers which to use through environment variables that each
//! driver reads: Mesa (`amdgpu`, `radeon`, `i915`, `xe`, `nouveau`) takes `DRI_PRIME` with the
//! place of the card on the PCI bus, and NVIDIA's proprietary driver takes its own offload
//! variables. Nothing here runs a program or changes the machine: it lists the cards that can
//! be chosen, read from `/sys`, and says what a program needs in its environment to use one.
//! A card that has no graphics driver (one that `vfio-pci` keeps for a virtual machine, for
//! example) is not offered, and what a driver puts in `/sys` is checked before it is used.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Most PCI devices looked at.
const MAX_PCI: usize = 512;
/// Most cards offered.
pub const MAX_CHOICES: usize = 8;

/// Which family of driver a card has, which is what decides how a program is pointed to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Driver {
    /// Mesa's drivers: `DRI_PRIME` chooses the card.
    Mesa,
    /// NVIDIA's proprietary driver: its offload variables choose it.
    Nvidia,
}

/// A card a program can be started on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Where it is on the bus: `0000:03:00.0`.
    pub pci: String,
    pub vendor: String,
    /// The name of its kernel driver (`amdgpu`).
    pub driver_name: String,
    pub driver: Driver,
    /// The card the machine started with, which is the one programs use unless told otherwise.
    pub primary: bool,
}

/// A PCI address: `dddd:bb:ss.f`, the one thing checked before it is used in a variable.
pub fn is_pci_address(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 12
        && bytes.get(4) == Some(&b':')
        && bytes.get(7) == Some(&b':')
        && bytes.get(10) == Some(&b'.')
        && text
            .chars()
            .enumerate()
            .all(|(i, c)| matches!(i, 4 | 7 | 10) || c.is_ascii_hexdigit())
}

fn text(path: &Path) -> Option<String> {
    let mut text = fs::read_to_string(path).ok()?;
    text.truncate(64);
    Some(text.trim().to_owned())
}

fn hex(path: &Path) -> Option<u32> {
    u32::from_str_radix(text(path)?.strip_prefix("0x")?, 16).ok()
}

fn vendor(id: u32) -> String {
    match id {
        0x1002 => "AMD".into(),
        0x8086 => "Intel".into(),
        0x10de => "NVIDIA".into(),
        other => format!("{other:04x}"),
    }
}

/// The family a driver belongs to, if it is one that programs can be pointed to.
fn family(driver: &str) -> Option<Driver> {
    match driver {
        "nvidia" => Some(Driver::Nvidia),
        "amdgpu" | "radeon" | "i915" | "xe" | "nouveau" => Some(Driver::Mesa),
        _ => None,
    }
}

fn driver_name(dir: &Path) -> Option<String> {
    let name = fs::read_link(dir.join("driver"))
        .ok()?
        .file_name()?
        .to_str()?
        .to_owned();
    Some(name)
}

/// The cards that can be chosen, in the order of their address.
pub fn detect(root: &Path) -> Vec<Choice> {
    let Ok(entries) = fs::read_dir(root.join("bus/pci/devices")) else {
        return vec![];
    };
    let mut found: Vec<Choice> = entries
        .flatten()
        .take(MAX_PCI)
        .filter_map(|entry| {
            let pci = entry
                .file_name()
                .into_string()
                .ok()
                .filter(|n| is_pci_address(n))?;
            let dir: PathBuf = entry.path();
            // The class 0x03 is every kind of display controller: VGA, 3D, other.
            (hex(&dir.join("class"))? >> 16 == 0x03).then_some(())?;
            let driver_name = driver_name(&dir)?;
            Some(Choice {
                vendor: vendor(hex(&dir.join("vendor"))?),
                driver: family(&driver_name)?,
                primary: text(&dir.join("boot_vga")).as_deref() == Some("1"),
                driver_name,
                pci,
            })
        })
        .collect();
    found.sort_by(|a, b| a.pci.cmp(&b.pci));
    found.truncate(MAX_CHOICES);
    found
}

/// Where GLVND keeps the files that tell EGL which vendors there are (`10_nvidia.json`,
/// `50_mesa.json`), in the order they are looked at: NixOS first, then the usual places.
const EGL_VENDOR_DIRS: [&str; 5] = [
    "/run/opengl-driver/share/glvnd/egl_vendor.d",
    "/run/current-system/sw/share/glvnd/egl_vendor.d",
    "/etc/glvnd/egl_vendor.d",
    "/usr/local/share/glvnd/egl_vendor.d",
    "/usr/share/glvnd/egl_vendor.d",
];
const NVIDIA_EGL: &str = "10_nvidia.json";
const MESA_EGL: &str = "50_mesa.json";

/// The folders to look for the EGL vendor files in, on this machine.
pub fn egl_vendor_dirs() -> Vec<PathBuf> {
    EGL_VENDOR_DIRS.iter().map(PathBuf::from).collect()
}

/// The variable that makes EGL use the vendor `file` names, if a folder of `dirs` has it and
/// its path is plain enough to be written unquoted. The name of the file is ours and so are
/// the folders: nothing a file says goes into the variable.
fn egl_vendor(dirs: &[PathBuf], file: &str) -> Option<String> {
    let path = dirs
        .iter()
        .map(|dir| dir.join(file))
        .find(|p| p.is_file())?;
    let path = path.to_str()?;
    let plain = path.starts_with('/')
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '.' | '-' | '+'));
    plain.then(|| format!("__EGL_VENDOR_LIBRARY_FILENAMES={path}"))
}

/// What the environment of a program needs so that it draws on `card`, among `cards`, the
/// ones the machine has, and with the EGL vendor files that `egl_dirs` has. Each entry is
/// `NAME=value`. A program that talks to Wayland uses EGL, not GLX, and with the vendors of
/// both makes installed EGL takes the first one that works (NVIDIA's, by the name of its file)
/// whatever card was asked for, so the vendor of the card is named too, when its file is found.
pub fn environment(card: &Choice, cards: &[Choice], egl_dirs: &[PathBuf]) -> Vec<String> {
    match card.driver {
        Driver::Nvidia => {
            let mut vars = vec![
                "__NV_PRIME_RENDER_OFFLOAD=1".into(),
                "__GLX_VENDOR_LIBRARY_NAME=nvidia".into(),
                "__VK_LAYER_NV_optimus=NVIDIA_only".into(),
            ];
            vars.extend(egl_vendor(egl_dirs, NVIDIA_EGL));
            vars
        }
        Driver::Mesa => {
            let mut vars = vec![format!(
                "DRI_PRIME=pci-{}",
                card.pci.replace([':', '.'], "_")
            )];
            // With NVIDIA's libraries installed, OpenGL goes to them unless told it is Mesa's turn.
            if cards.iter().any(|c| c.driver == Driver::Nvidia) {
                vars.push("__GLX_VENDOR_LIBRARY_NAME=mesa".into());
                vars.extend(egl_vendor(egl_dirs, MESA_EGL));
            }
            vars
        }
    }
}

/// The environment for the card at `pci`, read from the machine now: `None` if there is no
/// such card that can be chosen (it was taken away since it was offered).
pub fn environment_for(root: &Path, egl_dirs: &[PathBuf], pci: &str) -> Option<Vec<String>> {
    if !is_pci_address(pci) {
        return None;
    }
    let cards = detect(root);
    let card = cards.iter().find(|c| c.pci == pci)?;
    Some(environment(card, &cards, egl_dirs))
}

/// The variables as words to put in front of a command in a shell (`NAME=value NAME=value `),
/// or `None` if any is not made only of what is safe there unquoted. The ones made here are;
/// this is the check that keeps it so if a template is ever changed.
pub fn shell_prefix(vars: &[String]) -> Option<String> {
    let safe = |var: &String| {
        var.split_once('=').is_some_and(|(name, value)| {
            name.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && value.chars().all(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-' | '/' | '+')
                })
        })
    };
    vars.iter()
        .all(safe)
        .then(|| vars.iter().map(|var| format!("{var} ")).collect())
}

#[cfg(test)]
mod egl_tests;
#[cfg(test)]
mod tests;
