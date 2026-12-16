use super::*;

/// The pair of Alice in RFC 7748, section 6.1.
const ALICE_PRIVATE: &str = "dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=";
const ALICE_PUBLIC: &str = "hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=";

#[test]
fn the_public_key_is_the_one_of_the_standard() {
    assert_eq!(public_of(ALICE_PRIVATE).as_deref(), Some(ALICE_PUBLIC));
}

#[test]
fn what_is_not_a_private_key_has_no_public_one() {
    for text in [
        "",
        "short",
        "AAAA",
        &"A".repeat(44),
        "not base64 at all!!!!",
    ] {
        assert_eq!(public_of(text), None, "{text:?}");
    }
    let long = STANDARD.encode([1_u8; 33]);
    assert_eq!(public_of(&long), None);
    assert!(public_of(&format!("  {ALICE_PRIVATE}  ")).is_some());
}

#[test]
fn a_new_key_is_clamped_44_characters_and_different_each_time() {
    let one = generate().unwrap();
    let two = generate().unwrap();
    assert_ne!(one, two);
    assert_eq!(one.len(), 44);
    let bytes = STANDARD.decode(&one).unwrap();
    assert_eq!(bytes.len(), 32);
    assert_eq!(bytes[0] & 7, 0);
    assert_eq!(bytes[31] & 0xC0, 0x40);
    assert!(public_of(&one).is_some());
}

#[test]
fn a_new_key_is_one_the_importer_takes() {
    for _ in 0..20 {
        let key = generate().unwrap();
        let text = format!(
            "[Interface]\nPrivateKey = {key}\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = {key}\nAllowedIPs = 0.0.0.0/0\n"
        );
        assert!(sysdeck_core::vpn_import::wireguard("t", &text).is_ok());
    }
}

#[test]
fn clamping_sets_and_clears_the_bits_the_curve_wants() {
    let clamped = clamp([0xFF; 32]);
    assert_eq!((clamped[0], clamped[31]), (248, 127));
    let clamped = clamp([0; 32]);
    assert_eq!((clamped[0], clamped[31]), (0, 64));
}
