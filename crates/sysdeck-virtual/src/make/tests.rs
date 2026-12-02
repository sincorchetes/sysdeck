use super::*;

fn taken() -> Vec<String> {
    vec!["eth0".into(), "br0".into()]
}

#[test]
fn a_name_is_letters_digits_and_a_few_signs_up_to_fifteen_characters() {
    for good in ["br0", "vlan-10", "a.b_c", &"n".repeat(15)] {
        assert!(valid_name(good), "{good}");
    }
    for bad in [
        "",
        ".",
        "..",
        "has space",
        "n\u{e9}",
        "x\n",
        &"n".repeat(16),
    ] {
        assert!(!valid_name(bad), "{bad:?}");
    }
}

#[test]
fn a_bridge_needs_a_good_free_name_and_some_interfaces_but_not_too_many() {
    assert_eq!(check_bridge("br1", 1, &taken()), Ok(()));
    assert_eq!(check_bridge("br1", MAX_MEMBERS, &taken()), Ok(()));
    assert_eq!(check_bridge("bad name", 1, &taken()), Err(Refusal::BadName));
    assert_eq!(check_bridge("br0", 1, &taken()), Err(Refusal::NameTaken));
    assert_eq!(check_bridge("br1", 0, &taken()), Err(Refusal::NoMembers));
    assert_eq!(
        check_bridge("br1", MAX_MEMBERS + 1, &taken()),
        Err(Refusal::TooManyMembers)
    );
}

#[test]
fn a_vlan_needs_a_good_free_name_and_an_id_that_exists() {
    assert_eq!(check_vlan("vlan10", 10, &taken()), Ok(()));
    assert_eq!(check_vlan("vlan10", 1, &taken()), Ok(()));
    assert_eq!(check_vlan("vlan10", 4094, &taken()), Ok(()));
    assert_eq!(check_vlan("vlan10", 0, &taken()), Err(Refusal::BadId));
    assert_eq!(check_vlan("vlan10", 4095, &taken()), Err(Refusal::BadId));
    assert_eq!(check_vlan("eth0", 10, &taken()), Err(Refusal::NameTaken));
    assert_eq!(check_vlan("", 10, &taken()), Err(Refusal::BadName));
}

#[test]
fn a_vlan_without_a_name_is_named_after_its_interface_and_id() {
    assert_eq!(default_vlan_name("eth0", 20), "eth0.20");
}

#[test]
fn a_pppoe_needs_a_name_a_user_and_text_without_control_characters() {
    let free = |name: &str, user: &str, password: &str, service: &str| {
        check_pppoe(name, user, password, service, &taken())
    };
    assert_eq!(free("Movistar", "ana@isp", "secret", ""), Ok(()));
    assert_eq!(
        free("Movistar", "ana", "", ""),
        Ok(()),
        "some need no password"
    );
    assert_eq!(free("", "ana", "", ""), Err(Refusal::BadLabel));
    assert_eq!(
        free(&"n".repeat(MAX_LABEL + 1), "ana", "", ""),
        Err(Refusal::BadLabel)
    );
    assert_eq!(free("a\u{1b}", "ana", "", ""), Err(Refusal::BadLabel));
    assert_eq!(free("br0", "ana", "", ""), Err(Refusal::NameTaken));
    assert_eq!(free("Movistar", "", "", ""), Err(Refusal::NoUser));
    assert_eq!(free("Movistar", "a\nb", "", ""), Err(Refusal::BadText));
    assert_eq!(
        free("Movistar", "ana", &"p".repeat(MAX_TEXT + 1), ""),
        Err(Refusal::BadText)
    );
    assert_eq!(free("Movistar", "ana", "", "s\u{7}"), Err(Refusal::BadText));
}

#[test]
fn a_gre_or_ipip_tunnel_needs_a_usable_other_end_and_a_vxlan_needs_an_id() {
    use crate::model::Tunnel;
    let check = |tunnel, local: &str, remote: &str, id| {
        check_tunnel(tunnel, "tun0", local, remote, id, &taken())
    };
    assert_eq!(check(Tunnel::Gre, "", "10.0.0.2", 0), Ok(()));
    assert_eq!(check(Tunnel::Ipip, "10.0.0.1", "10.0.0.2", 0), Ok(()));
    assert_eq!(check(Tunnel::Gre, "", "", 0), Err(Refusal::NoRemote));
    assert_eq!(
        check(Tunnel::Gre, "", "224.0.0.1", 0),
        Err(Refusal::BadAddress),
        "no multicast"
    );
    for bad in [
        "0.0.0.0",
        "127.0.0.1",
        "255.255.255.255",
        "nope",
        "::1",
        "1.2.3",
    ] {
        assert_eq!(
            check(Tunnel::Gre, "", bad, 0),
            Err(Refusal::BadAddress),
            "{bad}"
        );
        assert_eq!(
            check(Tunnel::Gre, bad, "10.0.0.2", 0),
            Err(Refusal::BadAddress),
            "{bad}"
        );
    }
    assert_eq!(check(Tunnel::Vxlan, "", "", 10), Ok(()));
    assert_eq!(check(Tunnel::Vxlan, "", "239.1.1.1", 10), Ok(()), "a group");
    assert_eq!(check(Tunnel::Vxlan, "", "", 0), Err(Refusal::BadVni));
    assert_eq!(check(Tunnel::Vxlan, "", "", 16_777_215), Ok(()));
    assert_eq!(
        check(Tunnel::Vxlan, "", "", 16_777_216),
        Err(Refusal::BadVni)
    );
    assert_eq!(
        check_tunnel(Tunnel::Gre, "eth0", "", "10.0.0.2", 0, &taken()),
        Err(Refusal::NameTaken)
    );
    assert_eq!(
        check_tunnel(Tunnel::Gre, "bad name", "", "10.0.0.2", 0, &taken()),
        Err(Refusal::BadName)
    );
}
