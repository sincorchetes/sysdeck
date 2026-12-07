//! Bounded parser for USBGuard device rule strings (`allow id 046d:c52b ...`) and correlation
//! with `/sys/bus/usb/devices` entries.

use super::{GuardTarget, MAX_RULE, MAX_USB, UsbClass, UsbDevice, clean};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardEntry {
    pub id: u32,
    pub target: GuardTarget,
    pub vendor_id: String,
    pub product_id: String,
    pub serial: String,
    pub name: String,
    pub hash: String,
    pub via_port: String,
    pub classes: Vec<UsbClass>,
    pub raw_rule: String,
}

/// Parses a `(id, rule)` pair returned by `org.usbguard.Devices1.listDevices`.
pub fn parse_guard_entry(id: u32, rule: &str) -> Option<GuardEntry> {
    let bounded: String = rule
        .chars()
        .take(MAX_RULE)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = bounded.trim();
    let (target_word, rest) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
    let target = match target_word {
        "allow" => GuardTarget::Allow,
        "block" => GuardTarget::Block,
        "reject" => GuardTarget::Reject,
        _ => return None,
    };
    let (vendor_id, product_id) = extract_usb_id(rest).unwrap_or_default();
    let serial = extract_quoted(rest, "serial ");
    let name = extract_quoted(rest, "name ");
    let hash = extract_quoted(rest, "hash ");
    let via_port = extract_quoted(rest, "via-port ");
    let classes = extract_interfaces(rest);
    Some(GuardEntry {
        id,
        target,
        vendor_id,
        product_id,
        serial,
        name,
        hash,
        via_port,
        classes,
        raw_rule: trimmed.to_owned(),
    })
}

/// Correlates parsed USBGuard entries onto `sysfs_devices`, appending any USBGuard-only entries
/// (such as newly plugged devices blocked before full kernel descriptor setup).
pub fn merge_guard(mut sysfs: Vec<UsbDevice>, entries: Vec<GuardEntry>) -> Vec<UsbDevice> {
    let mut matched_guard = vec![false; entries.len()];
    for dev in &mut sysfs {
        let idx = entries
            .iter()
            .enumerate()
            .position(|(i, g)| {
                !matched_guard[i] && !g.via_port.is_empty() && g.via_port == dev.port
            })
            .or_else(|| {
                entries.iter().enumerate().position(|(i, g)| {
                    !matched_guard[i]
                        && g.vendor_id == dev.vendor_id
                        && g.product_id == dev.product_id
                        && (g.serial.is_empty() || dev.serial.is_empty() || g.serial == dev.serial)
                })
            });
        if let Some(i) = idx {
            matched_guard[i] = true;
            let g = &entries[i];
            dev.guard_id = Some(g.id);
            dev.guard_target = Some(g.target);
            dev.guard_hash = g.hash.clone();
            dev.guard_rule = Some(g.raw_rule.clone());
            if dev.product.is_empty() && !g.name.is_empty() {
                dev.product = g.name.clone();
            }
            for cls in &g.classes {
                if !dev.classes.contains(cls) {
                    dev.classes.push(*cls);
                }
            }
        }
    }
    for (i, g) in entries.into_iter().enumerate() {
        if matched_guard[i] || sysfs.len() >= MAX_USB {
            continue;
        }
        let port = if g.via_port.is_empty() {
            format!("guard-{}", g.id)
        } else {
            g.via_port
        };
        let is_root_hub = port.starts_with("usb");
        sysfs.push(UsbDevice {
            port,
            vendor_id: g.vendor_id,
            product_id: g.product_id,
            vendor: String::new(),
            product: g.name,
            serial: g.serial,
            speed_mbps: String::new(),
            authorized: g.target == GuardTarget::Allow,
            is_root_hub,
            classes: g.classes,
            guard_id: Some(g.id),
            guard_target: Some(g.target),
            guard_hash: g.hash,
            guard_rule: Some(g.raw_rule),
        });
    }
    sysfs
}

fn extract_usb_id(text: &str) -> Option<(String, String)> {
    for token in text.split_whitespace().collect::<Vec<_>>().windows(2) {
        if token[0] == "id"
            && let Some((v, p)) = token[1].split_once(':')
            && is_hex4(v)
            && is_hex4(p)
        {
            return Some((v.to_ascii_lowercase(), p.to_ascii_lowercase()));
        }
    }
    None
}

pub fn is_hex4(s: &str) -> bool {
    s.len() == 4 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn extract_quoted(text: &str, key_prefix: &str) -> String {
    let Some(pos) = text.find(key_prefix) else {
        return String::new();
    };
    let after = &text[pos + key_prefix.len()..];
    let Some(inner) = after.strip_prefix('"') else {
        return String::new();
    };
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            }
            '"' => break,
            other => out.push(other),
        }
    }
    clean(&out)
}

fn extract_interfaces(text: &str) -> Vec<UsbClass> {
    let Some(pos) = text.find("with-interface") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for tok in text[pos..].split(|c: char| c.is_whitespace() || matches!(c, '{' | '}')) {
        if let Some((cls_hex, _)) = tok.split_once(':')
            && cls_hex.len() == 2
            && let Some(cls) = UsbClass::from_hex(cls_hex)
            && !out.contains(&cls)
        {
            out.push(cls);
        }
    }
    out
}
