use super::{Event, ProtocolError};

#[test]
fn a_reason_that_is_not_known_is_refused() {
    for code in [0, 6, 255] {
        // A message of two bytes: failed, and the reason.
        let bytes = [0, 0, 0, 2, 7, code];

        let result = Event::read(&mut &bytes[..]);

        assert!(matches!(result, Err(ProtocolError::Malformed(_))), "{code}");
    }
}
