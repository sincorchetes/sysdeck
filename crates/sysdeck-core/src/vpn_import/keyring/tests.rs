use super::*;
use crate::vpn_import::{self, Imported};

const WITH_PASSWORD: &str = "remote a.example 1194\nca /ca.crt\nauth-user-pass\n";
const WITH_CERTIFICATE: &str = "remote a.example 1194\nca /ca.crt\ncert /c.crt\nkey /c.key\n";

fn flags_of(imported: &Imported) -> Option<String> {
    let data = imported.settings["vpn"]["data"].try_clone().ok()?;
    let held = HashMap::<String, String>::try_from(data).ok()?;
    held.get("password-flags").cloned()
}

#[test]
fn a_password_that_was_asked_each_time_is_left_to_the_keyring() {
    let imported = vpn_import::openvpn("work", WITH_PASSWORD).unwrap();
    assert_eq!(flags_of(&imported).as_deref(), Some("2"));
    let kept = imported.password_to_keyring();
    assert_eq!(flags_of(&kept).as_deref(), Some("1"));
}

#[test]
fn the_rest_of_the_profile_is_as_it_was() {
    let plain = vpn_import::openvpn("work", WITH_PASSWORD).unwrap();
    let kept = vpn_import::openvpn("work", WITH_PASSWORD)
        .unwrap()
        .password_to_keyring();
    assert_eq!(plain.name, kept.name);
    assert_eq!(plain.ignored, kept.ignored);
    let data = |imported: &Imported| {
        let mut held = HashMap::<String, String>::try_from(
            imported.settings["vpn"]["data"].try_clone().unwrap(),
        )
        .unwrap();
        held.remove("password-flags");
        held
    };
    assert_eq!(data(&plain), data(&kept));
}

#[test]
fn a_vpn_with_no_password_has_nothing_to_leave() {
    let imported = vpn_import::openvpn("work", WITH_CERTIFICATE).unwrap();
    assert_eq!(flags_of(&imported), None);
    assert_eq!(flags_of(&imported.password_to_keyring()), None);
}

#[test]
fn a_wireguard_profile_is_left_as_it_is_since_its_keys_stay_in_the_profile() {
    let text = "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\nAllowedIPs = 0.0.0.0/0\nEndpoint = 192.0.2.1:51820\n";
    let plain = vpn_import::wireguard("wg", text).unwrap();
    let kept = vpn_import::wireguard("wg", text)
        .unwrap()
        .password_to_keyring();
    assert!(plain == kept);
}
