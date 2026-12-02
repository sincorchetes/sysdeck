use std::collections::HashMap;

use zbus::{Array, OwnedVariant};

use super::*;
use crate::netconf::{Method, read_config};

pub(super) fn key(last: char) -> String {
    format!("{}{last}=", "B".repeat(42))
}

pub(super) fn conf() -> String {
    format!(
        "# a VPN\n[Interface]\nPrivateKey = {}\nAddress = 10.8.0.2/24, fd00::2/64\nDNS = 1.1.1.1, fd00::53, corp.example\nListenPort = 51820\nMTU = 1420\n\n[Peer]\nPublicKey = {}\nPresharedKey = {}\nAllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = vpn.example.com:51820\nPersistentKeepalive = 25\n",
        key('A'),
        key('E'),
        key('I')
    )
}

fn peers(imported: &Imported) -> Vec<HashMap<String, OwnedVariant>> {
    let list = imported.settings["wireguard"]["peers"]
        .downcast_ref::<Array>()
        .unwrap();
    list.iter()
        .map(|item| HashMap::try_from(item.try_to_owned().unwrap()).unwrap())
        .collect()
}

pub(super) fn text<'a>(section: &'a HashMap<String, OwnedVariant>, name: &str) -> &'a str {
    section[name].downcast_ref().unwrap()
}

pub(super) fn with(extra: &str) -> String {
    format!(
        "[Interface]\nPrivateKey = {}\nAddress = 10.8.0.2/24\n{extra}\n[Peer]\nPublicKey = {}\nAllowedIPs = 10.8.0.0/24\n",
        key('A'),
        key('E')
    )
}

#[test]
fn a_complete_configuration_becomes_a_wireguard_profile() {
    let imported = wireguard("work", &conf()).unwrap();
    assert_eq!(imported.name, "work");
    let connection = &imported.settings["connection"];
    assert_eq!(text(connection, "type"), "wireguard");
    assert_eq!(text(connection, "interface-name"), "work");
    let autoconnect: bool = connection["autoconnect"].downcast_ref().unwrap();
    assert!(!autoconnect, "a VPN is not brought up by itself");
    let section = &imported.settings["wireguard"];
    assert_eq!(text(section, "private-key"), key('A'));
    let port: u32 = section["listen-port"].downcast_ref().unwrap();
    let mtu: u32 = section["mtu"].downcast_ref().unwrap();
    assert_eq!((port, mtu), (51820, 1420));
}

#[test]
fn the_peers_keep_their_keys_endpoint_routes_and_keepalive() {
    let imported = wireguard("work", &conf()).unwrap();
    let list = peers(&imported);
    assert_eq!(list.len(), 1);
    let peer = &list[0];
    assert_eq!(text(peer, "public-key"), key('E'));
    assert_eq!(text(peer, "preshared-key"), key('I'));
    assert_eq!(text(peer, "endpoint"), "vpn.example.com:51820");
    let allowed = Vec::<String>::try_from(peer["allowed-ips"].try_clone().unwrap()).unwrap();
    assert_eq!(allowed, ["0.0.0.0/0", "::/0"]);
    let keepalive: u32 = peer["persistent-keepalive"].downcast_ref().unwrap();
    assert_eq!(keepalive, 25);
}

#[test]
fn the_addresses_and_name_servers_become_the_ip_settings_of_the_profile() {
    let imported = wireguard("work", &conf()).unwrap();
    let config = read_config(&imported.settings);
    assert_eq!(config.v4.method, Method::Manual);
    assert_eq!(config.v4.addresses[0].to_string(), "10.8.0.2/24");
    assert_eq!(config.v4.dns[0].to_string(), "1.1.1.1");
    assert_eq!(config.v6.method, Method::Manual);
    assert_eq!(config.v6.addresses[0].to_string(), "fd00::2/64");
    assert_eq!(config.v6.dns[0].to_string(), "fd00::53");
}

#[test]
fn search_domains_are_not_carried_over_and_are_said() {
    let imported = wireguard("work", &conf()).unwrap();
    assert_eq!(imported.ignored, ["DNSdomains"]);
}

#[test]
fn a_family_without_addresses_is_left_disabled_and_an_address_without_prefix_is_a_whole_one() {
    let imported = wireguard("w", &with("")).unwrap();
    let config = read_config(&imported.settings);
    assert_eq!(config.v6.method, Method::Disabled);
    let bare = format!(
        "[Interface]\nPrivateKey = {}\nAddress = 10.8.0.2, fd00::2\n[Peer]\nPublicKey = {}\n",
        key('A'),
        key('E')
    );
    let config = read_config(&wireguard("w", &bare).unwrap().settings);
    assert_eq!(config.v4.addresses[0].to_string(), "10.8.0.2/32");
    assert_eq!(config.v6.addresses[0].to_string(), "fd00::2/128");
}

#[test]
fn comments_blank_lines_case_and_spaces_do_not_matter_and_off_is_no_keepalive() {
    let text = format!(
        "[INTERFACE]  # mine\n  privatekey=  {}\naddress=10.8.0.2/24\n\n[ peer ]\nPUBLICKEY = {}\npersistentkeepalive = off\n",
        key('A'),
        key('E')
    );
    let imported = wireguard("w", &text).unwrap();
    let keepalive: u32 = peers(&imported)[0]["persistent-keepalive"]
        .downcast_ref()
        .unwrap();
    assert_eq!(keepalive, 0);
}

#[test]
fn what_runs_commands_is_refused_in_any_case() {
    for line in [
        "PostUp = iptables -A FORWARD -j ACCEPT",
        "preup = x",
        "PostDown = x",
        "PREDOWN = x",
    ] {
        let error = wireguard("w", &with(line)).unwrap_err();
        assert!(
            matches!(error, ImportError::Forbidden(_)),
            "{line}: {error:?}"
        );
    }
    assert_eq!(
        wireguard("w", &with("PostUp = x")),
        Err(ImportError::Forbidden("PostUp"))
    );
}

#[test]
fn settings_that_are_not_known_are_left_out_and_named() {
    let imported = wireguard("w", &with("Table = off\nSaveConfig = true\nFwMark = 0x1")).unwrap();
    assert_eq!(imported.ignored, ["table", "saveconfig", "fwmark"]);
}
