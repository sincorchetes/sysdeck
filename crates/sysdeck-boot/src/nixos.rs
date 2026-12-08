//! The boot loader and the kernel parameters as lines of a NixOS configuration.

use sysdeck_core::nix::{Config, Value};

use crate::{read::Firmware, tabs::Tab};

/// The loader in use, enabled.
fn loader(config: &mut Config, firmware: &Firmware) -> bool {
    let Some(loader) = firmware.loader.as_deref() else {
        return false;
    };
    let name = if loader.starts_with("systemd-boot") {
        "systemd-boot"
    } else if loader == "GRUB" {
        "grub"
    } else {
        return false;
    };
    config.set_in(&["boot", "loader", name, "enable"], Value::Bool(true));
    config.comment("Seconds the menu waits: boot.loader.timeout = 5;");
    true
}

/// The parameters in use, without the ones NixOS puts there to find its own system.
fn parameters(config: &mut Config, firmware: &Firmware) -> bool {
    let words: Vec<_> = firmware
        .parameters
        .iter()
        .filter(|w| !w.starts_with("init=") && !w.starts_with("initrd="))
        .map(|w| Value::Text(w.clone()))
        .collect();
    config.comment("The parameters in use now; NixOS adds some of them itself.");
    !words.is_empty() && config.set_in(&["boot", "kernelParams"], Value::List(words))
}

pub fn lines(firmware: &Firmware, tab: Tab) -> Option<String> {
    let mut config = Config::default();
    let found = match tab {
        Tab::Kernel => parameters(&mut config, firmware),
        Tab::Loader => loader(&mut config, firmware),
        _ => false,
    };
    found.then(|| config.render())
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
        let text = lines(&firmware, Tab::Loader).unwrap();
        assert!(
            text.contains("boot.loader.systemd-boot.enable = true;"),
            "{text}"
        );
        firmware.loader = Some("GRUB".into());
        let text = lines(&firmware, Tab::Loader).unwrap();
        assert!(text.contains("boot.loader.grub.enable"));
        firmware.loader = None;
        assert_eq!(lines(&firmware, Tab::Loader), None);
    }

    #[test]
    fn the_parameters_are_listed_without_the_ones_that_find_the_system() {
        let firmware = Firmware {
            parameters: ["init=/x", "initrd=/y", "quiet", "a=${evil}"]
                .map(String::from)
                .to_vec(),
            ..Firmware::default()
        };
        let text = lines(&firmware, Tab::Kernel).unwrap();
        assert!(
            text.contains("boot.kernelParams = [ \"quiet\" \"a=\\${evil}\" ];"),
            "{text}"
        );
        assert_eq!(lines(&firmware, Tab::Secure), None);
    }
}
