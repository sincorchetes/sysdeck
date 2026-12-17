use super::*;

#[test]
fn a_key_is_as_strong_as_its_type_and_its_size_say() {
    let cases = [
        ("ed25519", Some(Strength::Strong)),
        ("rsa-1024", Some(Strength::Weak)),
        ("rsa-2047", Some(Strength::Weak)),
        ("rsa-2048", Some(Strength::Moderate)),
        ("rsa-3071", Some(Strength::Moderate)),
        ("rsa-3072", Some(Strength::Strong)),
        ("rsa-4096", Some(Strength::Strong)),
        ("rsa-0", Some(Strength::Weak)),
        ("ecdsa-p256", Some(Strength::Moderate)),
        ("ecdsa-p384", Some(Strength::Strong)),
        ("ecdsa-p521", Some(Strength::Strong)),
        ("ssh-dss", Some(Strength::Weak)),
        ("sk-ssh-ed25519@openssh.com", Some(Strength::Strong)),
        ("sk-ecdsa-sha2-nistp256@openssh.com", Some(Strength::Strong)),
    ];
    for (kind, expected) in cases {
        assert_eq!(strength(kind), expected, "{kind}");
    }
}

#[test]
fn what_is_not_known_has_no_strength() {
    for kind in [
        "",
        "foo",
        "rsa-",
        "rsa-big",
        "ecdsa-p1",
        "ecdsa",
        "ed448",
        "ssh-future",
    ] {
        assert_eq!(strength(kind), None, "{kind:?}");
    }
}
