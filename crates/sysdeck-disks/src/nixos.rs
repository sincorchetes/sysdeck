//! Declarative NixOS configuration (`fileSystems`, `swapDevices`, `boot.initrd.luks.devices`)
//! for the block device under the cursor. sysdeck writes no configuration file: the user opens `#`
//! to read or copy the snippet for `configuration.nix` or `hardware-configuration.nix`.

use sysdeck_core::nix::{Config, Value};

use crate::model::{Block, Snapshot};

/// Builds the NixOS snippet for `block` on a declarative system, when `block` has a UUID and a
/// mounted filesystem, swap space, or LUKS container.
pub fn config(snapshot: &Snapshot, block: &Block, declarative: bool) -> Option<String> {
    if !declarative || !usable_uuid(&block.uuid) {
        return None;
    }
    let mut cfg = Config::default();
    if let Some(mount) = block.mounts.first() {
        if block.id_type.is_empty() {
            return None;
        }
        cfg.comment(
            "Mounted filesystem by UUID. Add to configuration.nix or hardware-configuration.nix.",
        );
        if let Some(backing_path) = &block.crypto_backing
            && let Some(luks) = snapshot.block(backing_path)
            && usable_uuid(&luks.uuid)
        {
            add_luks(&mut cfg, &luks.uuid);
        }
        let attrs = vec![
            (
                "device".to_owned(),
                Value::Text(format!("/dev/disk/by-uuid/{}", block.uuid)),
            ),
            ("fsType".to_owned(), Value::Text(block.id_type.clone())),
        ];
        cfg.set_in(&["fileSystems", mount], Value::Attrs(attrs));
        return Some(cfg.render());
    }
    if block.has_swap || block.id_type == "swap" {
        cfg.comment("Swap partition by UUID. Add to configuration.nix.");
        let item = Value::Attrs(vec![(
            "device".to_owned(),
            Value::Text(format!("/dev/disk/by-uuid/{}", block.uuid)),
        )]);
        cfg.set("swapDevices", Value::List(vec![item]));
        return Some(cfg.render());
    }
    if block.is_encrypted {
        cfg.comment("Encrypted LUKS volume by UUID. Mount its /dev/mapper/<name> in fileSystems.");
        add_luks(&mut cfg, &block.uuid);
        return Some(cfg.render());
    }
    None
}

fn add_luks(cfg: &mut Config, uuid: &str) {
    let mapper = format!("luks-{uuid}");
    let attrs = vec![(
        "device".to_owned(),
        Value::Text(format!("/dev/disk/by-uuid/{uuid}")),
    )];
    cfg.set_in(
        &["boot", "initrd", "luks", "devices", &mapper],
        Value::Attrs(attrs),
    );
}

fn usable_uuid(uuid: &str) -> bool {
    !uuid.is_empty()
        && uuid.len() <= 64
        && uuid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests;
