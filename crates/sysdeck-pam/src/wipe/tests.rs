use super::wipe;

#[test]
fn every_byte_is_set_to_zero() {
    let mut buffer = [0xAB; 64];
    wipe(&mut buffer);
    assert_eq!(buffer, [0; 64]);
}

#[test]
fn only_the_slice_given_is_touched() {
    let mut buffer = [0xAB; 8];
    wipe(&mut buffer[2..5]);
    assert_eq!(buffer, [0xAB, 0xAB, 0, 0, 0, 0xAB, 0xAB, 0xAB]);
}

#[test]
fn an_empty_slice_is_nothing_to_do() {
    wipe(&mut []);
}
