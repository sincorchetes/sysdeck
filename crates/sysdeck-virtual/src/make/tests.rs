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
