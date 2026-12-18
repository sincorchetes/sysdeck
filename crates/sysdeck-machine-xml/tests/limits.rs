//! The bounds of the record, as numbers: a test that uses the constants cannot see them move.

use sysdeck_machine_xml::limits::*;

#[test]
fn the_bounds_are_the_ones_of_the_record() {
    assert_eq!(MAX_XML_BYTES, 1_048_576);
    assert_eq!(MAX_DEPTH, 32);
    assert_eq!(MAX_ELEMENTS, 10_000);
    assert_eq!(MAX_ATTRIBUTES, 64);
    assert_eq!(MAX_TOTAL_ATTRIBUTES, 50_000);
    assert_eq!(MAX_NAME_BYTES, 128);
    assert_eq!(MAX_VALUE_BYTES, 8_192);
    assert_eq!(MAX_TEXT_BYTES, 65_536);
}
