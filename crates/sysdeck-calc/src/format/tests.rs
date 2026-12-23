use super::*;

fn dot(value: f64) -> String {
    display(value, DecimalMark::Dot).unwrap()
}

#[test]
fn the_noise_of_binary_is_hidden() {
    assert_eq!(dot(0.1 + 0.2), "0.3");
    assert_eq!(dot(1.0 / 3.0), "0.333333333333");
    assert_eq!(dot(2.0 / 3.0), "0.666666666667");
    assert_eq!(dot(std::f64::consts::PI), "3.14159265359");
    assert_eq!(dot(0.5_f64.sin().asin()), "0.5");
}

#[test]
fn whole_numbers_have_no_mark() {
    assert_eq!(dot(0.0), "0");
    assert_eq!(dot(1.0), "1");
    assert_eq!(dot(42.0), "42");
    assert_eq!(dot(100.0), "100");
    assert_eq!(dot(1_000_000.0), "1000000");
    assert_eq!(dot(-7.0), "-7");
    assert_eq!(dot(123_456_789_012.0), "123456789012");
}

#[test]
fn negative_zero_is_zero() {
    assert_eq!(dot(-0.0), "0");
    assert_eq!(dot(-1e-300 * 1e-300), "0");
    assert_eq!(dot(-0.0_f64.abs()), "0");
}

#[test]
fn fractions_and_signs() {
    assert_eq!(dot(3.5), "3.5");
    assert_eq!(dot(-3.5), "-3.5");
    assert_eq!(dot(0.25), "0.25");
    assert_eq!(dot(-0.25), "-0.25");
    assert_eq!(dot(12.375), "12.375");
    assert_eq!(dot(0.001), "0.001");
    assert_eq!(dot(0.00001), "0.00001");
}

#[test]
fn rounding_carries_into_the_integer_part() {
    assert_eq!(dot(0.999_999_999_999_9), "1");
    assert_eq!(dot(9.999_999_999_999_9), "10");
    assert_eq!(dot(99_999_999_999_999.9), "100000000000000");
}

#[test]
fn big_and_small_magnitudes_turn_scientific() {
    assert_eq!(dot(1e15), "1e15");
    assert_eq!(dot(1.5e20), "1.5e20");
    assert_eq!(dot(-1.5e20), "-1.5e20");
    assert_eq!(dot(1e-6), "1e-6");
    assert_eq!(dot(1.25e-7), "1.25e-7");
    assert_eq!(dot(1e300), "1e300");
    assert_eq!(dot(5e-324), "4.94065645841e-324");
    assert_eq!(dot(123_456_789_012_345.0), "123456789012000");
    assert_eq!(dot(999_999_999_999_999.0), "1e15");
}

#[test]
fn the_edge_between_plain_and_scientific() {
    assert_eq!(dot(99_999_999_999.0), "99999999999");
    assert_eq!(dot(99_999_999_999_999.0), "100000000000000");
    assert_eq!(dot(1e14), "100000000000000");
    assert_eq!(dot(0.00001), "0.00001");
    assert_eq!(dot(0.000_009_5), "9.5e-6");
}

#[test]
fn the_comma_mark() {
    assert_eq!(display(3.5, DecimalMark::Comma).unwrap(), "3,5");
    assert_eq!(display(-0.25, DecimalMark::Comma).unwrap(), "-0,25");
    assert_eq!(display(1.5e20, DecimalMark::Comma).unwrap(), "1,5e20");
    assert_eq!(display(42.0, DecimalMark::Comma).unwrap(), "42");
    assert_eq!(DecimalMark::default(), DecimalMark::Dot);
}

#[test]
fn what_is_not_a_number_has_no_text() {
    assert_eq!(display(f64::NAN, DecimalMark::Dot), None);
    assert_eq!(display(f64::INFINITY, DecimalMark::Dot), None);
    assert_eq!(display(f64::NEG_INFINITY, DecimalMark::Dot), None);
}

#[test]
fn the_text_reads_back_to_the_same_expression() {
    for value in [0.3, -12.375, 1.5e20, 1.25e-7, 1e15] {
        for mark in [DecimalMark::Dot, DecimalMark::Comma] {
            let text = display(value, mark).unwrap();
            let back = crate::evaluate(&text, &crate::Env::default()).unwrap();
            assert!((back - value).abs() <= value.abs() * 1e-11, "{text}");
        }
    }
}
