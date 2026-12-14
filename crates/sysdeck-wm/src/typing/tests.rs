use super::*;

#[test]
fn only_the_input_method_of_the_session_may_type_for_the_user() {
    assert!(ClientState::input_method().may_type_for_the_user());
    for other in [
        ClientState::default(),
        ClientState::bar(),
        ClientState::notifier(),
        ClientState::agent(),
        ClientState::shot(),
        ClientState::portal(),
        ClientState::recorder(),
        ClientState::locker(),
        ClientState::sandboxed(),
    ] {
        assert!(!other.may_type_for_the_user());
    }
}
