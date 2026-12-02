use std::collections::HashMap;

use super::*;

const TLS: &str = "client\ndev tun\nproto udp\nremote vpn.example.com 1195\nremote [fd00::1] 443 tcp\nca /etc/vpn/ca.crt\ncert /etc/vpn/me.crt\nkey /etc/vpn/me.key\ntls-auth /etc/vpn/ta.key 1\ncipher AES-256-GCM\nauth SHA256\nremote-cert-tls server\nreneg-sec 0\nnobind\nverb 3\nfoo-bar 1\n";

fn data(imported: &Imported) -> HashMap<String, String> {
    HashMap::try_from(imported.settings["vpn"]["data"].try_to_owned().unwrap()).unwrap()
}

#[test]
fn a_certificate_login_becomes_a_vpn_profile_of_the_plugin() {
    let imported = parse("work vpn", TLS).unwrap();
    assert_eq!(imported.name, "work vpn");
    let service: &str = (&imported.settings["vpn"]["service-type"])
        .try_into()
        .unwrap();
    assert_eq!(service, SERVICE);
    let kind: &str = (&imported.settings["connection"]["type"])
        .try_into()
        .unwrap();
    assert_eq!(kind, "vpn");
    let data = data(&imported);
    assert_eq!(data["connection-type"], "tls");
    assert_eq!(data["remote"], "vpn.example.com:1195, [fd00::1]:443");
    assert_eq!(data["proto-tcp"], "yes");
    assert_eq!(data["ca"], "/etc/vpn/ca.crt");
    assert_eq!(data["ta"], "/etc/vpn/ta.key");
    assert_eq!(data["ta-dir"], "1");
    assert_eq!(data["cipher"], "AES-256-GCM");
    assert_eq!(data["reneg-seconds"], "0");
    assert_eq!(data["dev-type"], "tun");
    assert!(!data.contains_key("password-flags"));
    assert_eq!(imported.ignored, ["foo-bar"]);
}

#[test]
fn a_password_makes_the_plugin_ask_each_time() {
    let file = "remote a.example 1194\nca /ca.crt\nauth-user-pass\n";
    let data = data(&parse("p", file).unwrap());
    assert_eq!(data["connection-type"], "password");
    assert_eq!(data["password-flags"], "2");
    let both = format!("{file}cert /c.crt\nkey /c.key\n");
    assert_eq!(
        self::data(&parse("p", &both).unwrap())["connection-type"],
        "password-tls"
    );
}

#[test]
fn what_runs_programs_refuses_the_file() {
    for directive in [
        "up /x.sh",
        "--down /x.sh",
        "plugin /p.so",
        "script-security 2",
        "tls-verify /v",
    ] {
        let file = format!("{TLS}{directive}\n");
        assert!(
            matches!(parse("v", &file), Err(ImportError::Forbidden(_))),
            "{directive}"
        );
    }
}

#[test]
fn certificates_inside_the_file_and_static_keys_are_refused() {
    let inline = format!("{TLS}<ca>\n-----BEGIN CERTIFICATE-----\n</ca>\n");
    assert_eq!(
        parse("v", &inline),
        Err(ImportError::Unsupported("inline certificates"))
    );
    let secret = format!("{TLS}secret /k\n");
    assert_eq!(
        parse("v", &secret),
        Err(ImportError::Unsupported("static key"))
    );
}

#[test]
fn what_is_missing_or_wrong_is_told() {
    assert_eq!(
        parse("v", "client\nca /c\nauth-user-pass\n"),
        Err(ImportError::Missing("remote"))
    );
    assert_eq!(
        parse("v", "remote a 1\n"),
        Err(ImportError::Missing("cert"))
    );
    assert_eq!(
        parse("v", "remote a 1\nauth-user-pass\n"),
        Err(ImportError::Missing("ca"))
    );
    assert_eq!(
        parse("v", "remote a 99999\n"),
        Err(ImportError::Bad(1, "port"))
    );
    assert_eq!(
        parse("v", "remote bad;host 1\n"),
        Err(ImportError::Bad(1, "endpoint"))
    );
    assert_eq!(
        parse("v", "remote a 1\nca relative.crt\n"),
        Err(ImportError::Bad(2, "path"))
    );
    assert_eq!(
        parse("v", "remote a 1\ncipher a;b\n"),
        Err(ImportError::Bad(2, "value"))
    );
}

#[test]
fn files_and_lists_are_bounded() {
    let big = "#".repeat(MAX_FILE + 1);
    assert_eq!(parse("v", &big), Err(ImportError::TooLarge));
    let many: String = (0..9).map(|i| format!("remote h{i} 1\n")).collect();
    assert_eq!(parse("v", &many), Err(ImportError::TooMany("servers")));
}

#[test]
fn it_is_told_apart_from_other_files() {
    assert!(looks_like_openvpn("client\n"));
    assert!(looks_like_openvpn("  remote a 1\n"));
    assert!(!looks_like_openvpn("nothing here\n"));
    assert!(crate::vpn_import::import("x", TLS).is_ok());
}
