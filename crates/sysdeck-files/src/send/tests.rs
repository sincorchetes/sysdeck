use super::*;

#[test]
fn an_address_is_six_pairs_of_hexadecimal_digits() {
    assert!(valid_address("AA:bb:00:11:22:3F"));
    for bad in [
        "",
        "AA:BB:CC:DD:EE",
        "AA:BB:CC:DD:EE:FF:00",
        "AA:BB:CC:DD:EE:GG",
        "AABBCCDDEEFF",
        "A:BB:CC:DD:EE:FF",
        "AA:BB:CC:DD:EE:F\n",
    ] {
        assert!(!valid_address(bad), "{bad:?}");
    }
}

#[test]
fn a_cancel_is_shared_by_its_clones_and_equal_only_to_them() {
    let one = Cancel::default();
    let same = one.clone();
    assert!(!same.is_cancelled());
    one.cancel();
    assert!(same.is_cancelled());
    assert_eq!(one, same);
    assert_ne!(one, Cancel::default());
}
