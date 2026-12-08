//! The boot loader as lines of a NixOS configuration.

use sysdeck_core::nix::{Config, Value};

use crate::read::Firmware;

pub fn lines(firmware: &Firmware) -> Option<String> {
    let loader = firmware.loader.as_deref()?;
    let name = if loader.starts_with("systemd-boot") {
        "systemd-boot"
    } else if loader == "GRUB" {
        "grub"
    } else {
        return None;
    };
    let mut config = Config::default();
    config.set_in(&["boot", "loader", name, "enable"], Value::Bool(true));
    config.comment("Seconds the menu waits: boot.loader.timeout = 5;");
    config.comment("Kernel parameters: boot.kernelParams = [ \"quiet\" ];");
    Some(config.render())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loader_in_use_is_enabled() {
        let mut firmware = Firmware {
            loader: Some("systemd-boot 262".into()),
            ..Firmware::default()
        };
        let text = lines(&firmware).unwrap();
        assert!(
            text.contains("boot.loader.systemd-boot.enable = true;"),
            "{text}"
        );
        firmware.loader = Some("GRUB".into());
        assert!(
            lines(&firmware)
                .unwrap()
                .contains("boot.loader.grub.enable")
        );
        firmware.loader = None;
        assert_eq!(lines(&firmware), None);
    }
}
