use super::*;

fn of(value: f64) -> (String, String, String) {
    let radix = radix(value).unwrap();
    (radix.hex, radix.bin, radix.oct)
}

#[test]
fn a_whole_number_is_told_in_three_bases() {
    assert_eq!(
        of(255.0),
        ("0xFF".into(), "0b11111111".into(), "0o377".into())
    );
    assert_eq!(of(8.0), ("0x8".into(), "0b1000".into(), "0o10".into()));
    assert_eq!(of(1.0), ("0x1".into(), "0b1".into(), "0o1".into()));
}

#[test]
fn zero_and_negative_zero_are_zero() {
    for zero in [0.0, -0.0] {
        assert_eq!(of(zero), ("0x0".into(), "0b0".into(), "0o0".into()));
    }
}

#[test]
fn the_sign_goes_before_the_prefix() {
    assert_eq!(
        of(-255.0),
        ("-0xFF".into(), "-0b11111111".into(), "-0o377".into())
    );
    assert_eq!(of(-1.0).0, "-0x1");
}

#[test]
fn what_is_not_a_whole_number_has_no_bases() {
    for value in [0.5, -2.25, 1e-9, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(radix(value), None, "{value}");
    }
}

#[test]
fn the_limit_is_where_an_f64_stops_being_exact() {
    assert_eq!(of(9_007_199_254_740_992.0).0, "0x20000000000000");
    assert_eq!(of(-9_007_199_254_740_992.0).0, "-0x20000000000000");
    assert_eq!(radix(9_007_199_254_740_994.0), None);
    assert_eq!(radix(-9_007_199_254_740_994.0), None);
    assert_eq!(radix(1e300), None);
    assert_eq!(of(9_007_199_254_740_991.0).0, "0x1FFFFFFFFFFFFF");
}
