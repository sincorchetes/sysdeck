//! The rows of each plugin we know. The keys are the ones each plugin reads from `vpn.data`,
//! taken from the headers of its source (`nm-service-defines.h`), not guessed: a key the
//! plugin does not know is saved and ignored, and the VPN does not connect.

use super::{Field, Kind, field, required};

const fn text(key: &'static str, label: &'static str) -> Field {
    field(key, label, Kind::Text)
}

const fn toggle(key: &'static str, label: &'static str) -> Field {
    field(key, label, Kind::Toggle)
}

const OPENVPN: &[Field] = &[
    field(
        "connection-type",
        "field_authentication",
        Kind::Choice(&[
            ("tls", "Certificates (TLS)"),
            ("password", "Password"),
            ("password-tls", "Password with certificates (TLS)"),
            ("static-key", "Static key"),
        ]),
    ),
    required("remote", "field_gateway"),
    text("port", "field_port"),
    toggle("proto-tcp", "field_tcp"),
    text("username", "field_user"),
    text("ca", "field_ca"),
    text("cert", "field_user_cert"),
    text("key", "field_user_key"),
    text("ta", "field_tls_auth"),
    text("cipher", "field_cipher"),
    text("auth", "field_hmac"),
];

const OPENCONNECT: &[Field] = &[
    field(
        "protocol",
        "field_protocol",
        Kind::Choice(&[
            ("anyconnect", "Cisco AnyConnect"),
            ("nc", "Juniper Network Connect"),
            ("gp", "Palo Alto GlobalProtect"),
            ("pulse", "Pulse Connect Secure"),
            ("f5", "F5 BIG-IP"),
            ("fortinet", "Fortinet SSL VPN"),
            ("array", "Array Networks SSL VPN"),
        ]),
    ),
    required("gateway", "field_gateway"),
    text("cacert", "field_ca"),
    text("usercert", "field_user_cert"),
    text("userkey", "field_user_key"),
    text("proxy", "field_proxy"),
    text("useragent", "field_user_agent"),
    toggle("enable_csd_trojan", "field_trojan"),
    text("csd_wrapper", "field_trojan_script"),
];

const FORTISSLVPN: &[Field] = &[
    required("gateway", "field_gateway"),
    text("user", "field_user"),
    text("realm", "field_realm"),
    text("ca", "field_ca"),
    text("cert", "field_user_cert"),
    text("key", "field_user_key"),
    text("trusted-cert", "field_trusted_cert"),
];

const SSTP: &[Field] = &[
    required("gateway", "field_gateway"),
    field(
        "connection-type",
        "field_authentication",
        Kind::Choice(&[("password", "Password"), ("tls", "Certificates (TLS)")]),
    ),
    text("user", "field_user"),
    text("domain", "field_domain"),
    text("ca-cert", "field_ca"),
    toggle("ignore-cert-warn", "field_ignore_cert"),
    text("proxy-server", "field_proxy_server"),
    text("proxy-port", "field_proxy_port"),
    text("proxy-user", "field_proxy_user"),
];

const L2TP: &[Field] = &[
    required("gateway", "field_gateway"),
    field(
        "user-auth-type",
        "field_authentication",
        Kind::Choice(&[("password", "Password"), ("tls", "Certificates (TLS)")]),
    ),
    text("user", "field_user"),
    text("domain", "field_domain"),
    text("user-ca", "field_ca"),
    text("user-cert", "field_user_cert"),
    text("user-key", "field_user_key"),
    toggle("ipsec-enabled", "field_ipsec"),
    text("ipsec-remote-id", "field_remote_id"),
    text("ipsec-group-name", "field_group"),
    text("ipsec-ike", "field_ike"),
    text("ipsec-esp", "field_esp"),
];

const LIBRESWAN: &[Field] = &[
    required("right", "field_gateway"),
    text("leftid", "field_group"),
    text("leftxauthusername", "field_user"),
    text("Domain", "field_domain"),
    text("rightid", "field_remote_id"),
    text("ike", "field_ike"),
    text("esp", "field_esp"),
    text("vendor", "field_vendor"),
    field(
        "ikev2",
        "field_ikev2",
        Kind::Choice(&[
            ("no", "No"),
            ("never", "Never"),
            ("yes", "Yes"),
            ("propose", "Propose"),
            ("insist", "Insist"),
        ]),
    ),
];

const IODINE: &[Field] = &[
    required("topdomain", "field_topdomain"),
    text("nameserver", "field_nameserver"),
    text("fragsize", "field_fragsize"),
];

const SSH: &[Field] = &[
    required("remote", "field_gateway"),
    text("port", "field_port"),
    field(
        "auth-type",
        "field_authentication",
        Kind::Choice(&[
            ("ssh-agent", "SSH agent"),
            ("password", "Password"),
            ("key", "Key file"),
        ]),
    ),
    text("remote-username", "field_user"),
    text("key-file", "field_key_file"),
    required("remote-ip", "field_remote_ip"),
    required("local-ip", "field_local_ip"),
    required("netmask", "field_netmask"),
    text("tunnel-mtu", "field_tunnel_mtu"),
    toggle("sudo", "field_sudo"),
];

const VPNC: &[Field] = &[
    required("IPSec gateway", "field_gateway"),
    required("IPSec ID", "field_group"),
    text("Xauth username", "field_user"),
    text("Domain", "field_domain"),
    field(
        "Vendor",
        "field_vendor",
        Kind::Choice(&[("cisco", "Cisco"), ("netscreen", "Netscreen")]),
    ),
    field(
        "IKE Authmode",
        "field_authentication",
        Kind::Choice(&[
            ("psk", "Pre-shared key"),
            ("hybrid", "Hybrid (certificate)"),
        ]),
    ),
    text("CA-File", "field_ca"),
    field(
        "NAT Traversal Mode",
        "field_nat_mode",
        Kind::Choice(&[
            ("natt", "NAT-T when available"),
            ("none", "Disabled"),
            ("force-natt", "NAT-T always"),
            ("cisco-udp", "Cisco UDP"),
        ]),
    ),
    field(
        "IKE DH Group",
        "field_dh_group",
        Kind::Choice(&[
            ("dh2", "DH group 2"),
            ("dh1", "DH group 1"),
            ("dh5", "DH group 5"),
        ]),
    ),
    field(
        "Perfect Forward Secrecy",
        "field_pfs",
        Kind::Choice(&[
            ("server", "Server decides"),
            ("nopfs", "Off"),
            ("dh1", "DH group 1"),
            ("dh2", "DH group 2"),
            ("dh5", "DH group 5"),
        ]),
    ),
    text("Application Version", "field_app_version"),
];

const PPTP: &[Field] = &[
    required("gateway", "field_gateway"),
    text("user", "field_user"),
    text("domain", "field_domain"),
    toggle("refuse-eap", "field_refuse_eap"),
    toggle("refuse-pap", "field_refuse_pap"),
    toggle("refuse-chap", "field_refuse_chap"),
    toggle("refuse-mschap", "field_refuse_mschap"),
    toggle("refuse-mschapv2", "field_refuse_mschapv2"),
    toggle("require-mppe", "field_mppe"),
    toggle("require-mppe-128", "field_mppe_128"),
    toggle("mppe-stateful", "field_mppe_stateful"),
];

const STRONGSWAN: &[Field] = &[
    required("address", "field_gateway"),
    field(
        "method",
        "field_authentication",
        Kind::Choice(&[
            ("key", "Certificate and private key"),
            ("agent", "Certificate and SSH agent"),
            ("smartcard", "Smartcard"),
            ("eap", "EAP (user name and password)"),
            ("psk", "Pre-shared key"),
        ]),
    ),
    text("certificate", "field_ca"),
    text("usercert", "field_user_cert"),
    text("userkey", "field_user_key"),
    text("user", "field_user"),
    text("local-identity", "field_local_id"),
    text("remote-identity", "field_remote_id"),
    toggle("virtual", "field_virtual"),
    toggle("encap", "field_udp_encap"),
    toggle("ipcomp", "field_ipcomp"),
    toggle("proposal", "field_proposal"),
    text("ike", "field_ike"),
    text("esp", "field_esp"),
];

/// The rows for the plugin named `plugin` (the name its service ends in), if we know it.
pub fn fields(plugin: &str) -> Option<&'static [Field]> {
    match plugin {
        "vpnc" => Some(VPNC),
        "pptp" => Some(PPTP),
        "strongswan" => Some(STRONGSWAN),
        "openvpn" => Some(OPENVPN),
        "openconnect" => Some(OPENCONNECT),
        "fortisslvpn" => Some(FORTISSLVPN),
        "sstp" => Some(SSTP),
        "l2tp" => Some(L2TP),
        "libreswan" => Some(LIBRESWAN),
        "iodine" => Some(IODINE),
        "ssh" => Some(SSH),
        _ => None,
    }
}
