use super::*;

#[test]
fn what_the_caller_gave_is_made_safe_for_the_journal() {
    assert_eq!(printable("0000:03:00.0"), "0000:03:00.0");
    assert_eq!(printable("a\u{1b}[2J\nb"), "a?[2J?b");
    assert_eq!(printable(&"x".repeat(100)).len(), 48);
}
