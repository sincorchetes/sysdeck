use super::shown;
use sysdeck_entry::protocol::MAX_TEXT;

#[test]
fn what_pam_says_is_shown_as_text_with_no_control_characters() {
    assert_eq!(shown(b"Password: "), "Password: ");
    assert_eq!(shown(b"a\x1b[31mred\r\n\0"), "a[31mred");
    assert_eq!(shown(b"caf\xff"), "caf\u{fffd}");
}

#[test]
fn a_long_message_is_cut_to_what_the_protocol_takes_without_splitting_a_character() {
    assert_eq!(shown(&[b'a'; MAX_TEXT]).len(), MAX_TEXT);
    assert_eq!(shown(&[b'a'; MAX_TEXT + 1]).len(), MAX_TEXT);

    // Two bytes each, after one of one: the last does not fit whole.
    let accented = format!("a{}", "é".repeat(MAX_TEXT));

    assert_eq!(shown(accented.as_bytes()).len(), MAX_TEXT - 1);
}
