use sysdeck_core::netconf::{Method, parse_addresses, parse_ip, parse_ips};

use super::*;

const SERVER: &str = "# installed by cloud-init
network:
  version: 2
  renderer: networkd
  ethernets:
    ens3:
      dhcp4: yes
      match:
        macaddress: \"52:54:00:aa:bb:cc\"
      nameservers:
        search: [example.org]
    ens4: {}
    ens5:
      addresses: [10.5.0.2/24]
      routes:
        - to: default
          via: 10.5.0.1
        - to: 10.9.0.0/16
          via: 10.5.0.9
          table: 100
";

fn files() -> Vec<File> {
    vec![("50-cloud-init.yaml".into(), SERVER.into())]
}

fn one(files: &[File], name: &str) -> Interface {
    interfaces(files)
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
}

/// The files after a change.
fn after(files: &[File], change: Change) -> Vec<File> {
    let mut all = files.to_vec();
    for (name, text) in apply(files, &change).unwrap() {
        match all.iter_mut().find(|(n, _)| *n == name) {
            Some(file) => file.1 = text,
            None => all.push((name, text)),
        }
    }
    all
}

#[test]
fn the_interfaces_are_read_with_their_settings() {
    let ens3 = one(&files(), "ens3");
    assert_eq!(ens3.section, Section::Ethernet);
    assert_eq!(ens3.ip.v4.method, Method::Auto);
    let ens5 = one(&files(), "ens5");
    assert_eq!(ens5.ip.v4.method, Method::Manual);
    assert_eq!(ens5.ip.v4.gateway, Some(parse_ip("10.5.0.1").unwrap()));
    assert!(
        ens5.ip.v4.routes.is_empty(),
        "a route with a table is not ours"
    );
}

#[test]
fn new_ip_settings_keep_everything_sysdeck_does_not_manage() {
    let mut ip = one(&files(), "ens3").ip;
    ip.v4.method = Method::Manual;
    ip.v4.addresses = parse_addresses("192.0.2.10/24").unwrap();
    ip.v4.gateway = Some(parse_ip("192.0.2.1").unwrap());
    ip.v4.dns = parse_ips("1.1.1.1").unwrap();
    let changed = after(&files(), Change::SetIp("ens3".into(), Box::new(ip.clone())));
    assert_eq!(one(&changed, "ens3").ip.v4, ip.v4);
    let text = &changed[0].1;
    for kept in ["52:54:00:aa:bb:cc", "example.org", "networkd", "table"] {
        assert!(text.contains(kept), "{kept} lost in {text}");
    }
}

#[test]
fn a_route_with_options_survives_editing_its_interface() {
    let ip = one(&files(), "ens5").ip;
    let changed = after(&files(), Change::SetIp("ens5".into(), Box::new(ip)));
    assert!(changed[0].1.contains("table"), "{}", changed[0].1);
    assert!(changed[0].1.contains("10.5.0.1"));
}

#[test]
fn an_interface_is_turned_off_and_on() {
    let off = after(&files(), Change::SetEnabled("ens3".into(), false));
    assert!(!one(&off, "ens3").enabled);
    let on = after(&off, Change::SetEnabled("ens3".into(), true));
    assert!(one(&on, "ens3").enabled);
}

#[test]
fn virtual_interfaces_go_to_sysdecks_file_and_come_out_again() {
    let bridge = Change::AddBridge {
        name: "br0".into(),
        members: vec!["ens4".into(), "ens9".into()],
    };
    let with = after(&files(), bridge);
    let br0 = one(&with, "br0");
    assert_eq!(
        (br0.file.as_str(), br0.section),
        (OWN_FILE, Section::Bridge)
    );
    assert_eq!(br0.over, ["ens4", "ens9"]);
    assert_eq!(one(&with, "ens9").file, OWN_FILE);
    assert_eq!(with[0].1, SERVER, "the other file keeps its comments");
    let without = after(&with, Change::Delete("br0".into()));
    assert!(
        interfaces(&without)
            .unwrap()
            .iter()
            .all(|i| i.name != "br0")
    );
    assert!(!without[1].1.contains("bridges"), "{}", without[1].1);
    let vlan = Change::AddVlan {
        name: "ens3.7".into(),
        link: "ens3".into(),
        id: 7,
    };
    assert_eq!(one(&after(&files(), vlan), "ens3.7").over, ["ens3"]);
}

#[test]
fn what_would_break_the_network_is_refused() {
    let refused = |files: &[File], change| apply(files, &change).unwrap_err();
    let bond = |member: &str| Change::AddBond {
        name: "bond0".into(),
        mode: "active-backup".into(),
        members: vec![member.into()],
    };
    assert_eq!(refused(&files(), bond("ens3")), Refusal::InUse);
    assert_eq!(refused(&files(), bond("ens5")), Refusal::InUse);
    assert_eq!(
        refused(&files(), Change::Delete("ens3".into())),
        Refusal::NotVirtual
    );
    assert_eq!(
        refused(&files(), Change::Delete("nope".into())),
        Refusal::Missing
    );
    let with = after(&files(), bond("ens4"));
    assert_eq!(refused(&with, bond("ens4")), Refusal::InUse);
    let twice = [files(), vec![("60-x.yaml".into(), SERVER.into())]].concat();
    assert_eq!(
        refused(&twice, Change::SetEnabled("ens3".into(), false)),
        Refusal::Several
    );
    let broken = vec![("x.yaml".to_owned(), "network: [".to_owned())];
    assert_eq!(
        refused(&broken, Change::Delete("a".into())),
        Refusal::Unreadable("x.yaml".into())
    );
}

#[test]
fn what_is_written_has_to_be_read_back_as_the_document_that_was_changed() {
    let changed = parse(&[("a.yaml".to_owned(), "network: {version: 2}".to_owned())]).unwrap();
    let same = [("a.yaml".to_owned(), "network:\n  version: 2\n".to_owned())];
    assert_eq!(read_back(&same, &changed), Ok(()));
    // Another document under the name.
    let other = [("a.yaml".to_owned(), "network:\n  version: 3\n".to_owned())];
    assert_eq!(
        read_back(&other, &changed),
        Err(Refusal::Unreadable("a.yaml".into()))
    );
    // The same document under another name is not the file that was changed.
    let renamed = [("b.yaml".to_owned(), "network:\n  version: 2\n".to_owned())];
    assert_eq!(
        read_back(&renamed, &changed),
        Err(Refusal::Unreadable("b.yaml".into()))
    );
    // Text that is not a document netplan reads.
    let broken = [("a.yaml".to_owned(), "network: [".to_owned())];
    assert!(read_back(&broken, &changed).is_err());
}
