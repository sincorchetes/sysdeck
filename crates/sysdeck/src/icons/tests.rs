use std::collections::HashSet;

use super::*;

const IDS: [&str; 25] = [
    "bluetooth",
    "wifi",
    "ethernet",
    "virtual",
    "mobile",
    "vpn",
    "audio",
    "firewall",
    "tasks",
    "power",
    "sensors",
    "files",
    "terminal",
    "settings",
    "users",
    "sshkeys",
    "disks",
    "volumes",
    "usb",
    "firmware",
    "containers",
    "apps",
    "sysctl",
    "boot",
    "networkd",
];

#[test]
fn every_module_has_its_own_single_letter() {
    let letters: HashSet<&str> = IDS.iter().map(|id| letter(id)).collect();
    assert_eq!(letters.len(), IDS.len());
    assert!(letters.iter().all(|l| l.chars().count() == 1 && *l != "?"));
}

#[test]
fn a_module_that_is_not_known_gets_a_question_mark() {
    assert_eq!(letter("nothing"), "?");
}
