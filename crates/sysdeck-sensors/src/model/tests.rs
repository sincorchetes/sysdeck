use super::*;

#[test]
fn every_kind_has_its_own_unit() {
    let units: std::collections::HashSet<_> = Kind::ALL.iter().map(|k| k.unit()).collect();
    assert_eq!(units.len(), Kind::ALL.len());
}

#[test]
fn a_text_from_sys_is_cleaned_and_bounded() {
    assert_eq!(clean("a\u{1b}b\n", 10), "a?b?");
    assert_eq!(clean(&"x".repeat(100), 8).len(), 8);
}
