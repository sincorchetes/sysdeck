//! Declarative NixOS configuration (`services.fwupd.enable = true;`) for `#`.
//! Firmware itself lives in hardware flash / NVRAM rather than `/etc`, so live updates still run
//! on NixOS while `#` shows how to keep `fwupd` enabled in `configuration.nix`.

use sysdeck_core::nix::{Config, Value};

pub fn config(declarative: bool) -> Option<String> {
    if !declarative {
        return None;
    }
    let mut cfg = Config::default();
    cfg.comment("Enable the fwupd daemon for UEFI, LVFS and peripheral firmware updates.");
    cfg.set("services.fwupd.enable", Value::Bool(true));
    Some(cfg.render())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_fwupd_enable_only_on_declarative_systems() {
        assert_eq!(config(false), None);
        let nix = config(true).unwrap();
        assert!(nix.contains("services.fwupd.enable = true;"), "{nix}");
    }
}
