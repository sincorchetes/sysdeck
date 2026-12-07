//! Declarative NixOS configuration (`services.usbguard` and `services.hardware.bolt`) built from
//! the current snapshot. sysdeck writes no file: `#` displays the snippet for `configuration.nix`.

use sysdeck_core::nix::{Config, Value};

use crate::model::{BoltState, GuardTarget, Snapshot, UsbDevice, rule::is_hex4};

pub fn config(snapshot: &Snapshot, declarative: bool) -> Option<String> {
    if !declarative {
        return None;
    }
    let has_bolt = matches!(&snapshot.bolt, BoltState::Active { .. });
    let rules = allowed_rules(&snapshot.usb);
    if rules.is_empty() && !has_bolt {
        return None;
    }
    let mut cfg = Config::default();
    if !rules.is_empty() {
        cfg.comment(
            "USBGuard policy allowing the currently authorized USB devices (including keyboards and hubs).",
        );
        cfg.set("services.usbguard.enable", Value::Bool(true));
        cfg.set("services.usbguard.dbus.enable", Value::Bool(true));
        cfg.set("services.usbguard.rules", Value::Text(rules.join("\n")));
    }
    if has_bolt {
        cfg.comment("Thunderbolt / USB4 authorization daemon (boltd).");
        cfg.set("services.hardware.bolt.enable", Value::Bool(true));
    }
    Some(cfg.render())
}

fn allowed_rules(devices: &[UsbDevice]) -> Vec<String> {
    let mut out = Vec::new();
    for dev in devices {
        let allowed = match dev.guard_target {
            Some(target) => target == GuardTarget::Allow,
            None => dev.authorized,
        };
        if !allowed {
            continue;
        }
        if let Some(raw) = &dev.guard_rule
            && raw.starts_with("allow ")
            && !raw.chars().any(char::is_control)
        {
            out.push(raw.clone());
            continue;
        }
        if is_hex4(&dev.vendor_id) && is_hex4(&dev.product_id) {
            let mut rule = format!("allow id {}:{}", dev.vendor_id, dev.product_id);
            if !dev.serial.is_empty() && safe_rule_token(&dev.serial) {
                rule.push_str(&format!(" serial \"{}\"", escape_rule_str(&dev.serial)));
            }
            if !dev.product.is_empty() && safe_rule_token(&dev.product) {
                rule.push_str(&format!(" name \"{}\"", escape_rule_str(&dev.product)));
            }
            out.push(rule);
        }
    }
    out
}

fn safe_rule_token(s: &str) -> bool {
    !s.chars().any(char::is_control)
}

fn escape_rule_str(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests;
