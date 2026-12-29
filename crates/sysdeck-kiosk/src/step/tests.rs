use super::*;

#[test]
fn the_step_comes_first_and_the_cause_is_kept() {
    let error = io::Error::from_raw_os_error(13);
    let said = during("set the mode")(error);
    assert!(said.to_string().starts_with("set the mode: "));
    assert!(said.to_string().contains("os error 13"));
}

#[test]
fn the_kind_is_kept() {
    let said = during("open the card")(io::Error::from(io::ErrorKind::PermissionDenied));
    assert_eq!(said.kind(), io::ErrorKind::PermissionDenied);
}
