use super::ClientState;

#[test]
fn only_the_portal_and_the_recorder_see_the_screen() {
    assert!(ClientState::portal().may_see_the_screen());
    assert!(ClientState::recorder().may_see_the_screen());
    for other in [
        ClientState::default(),
        ClientState::locker(),
        ClientState::bar(),
        ClientState::notifier(),
        ClientState::agent(),
        ClientState::shot(),
        ClientState::confirm(),
    ] {
        assert!(!other.may_see_the_screen());
    }
}

#[test]
fn the_box_that_confirms_a_recording_has_a_window_to_ask_in_and_nothing_more() {
    let confirm = ClientState::confirm();
    // Its box is over the windows and has the keyboard, like the password one.
    assert!(confirm.may_draw_over());
    assert!(confirm.may_take_the_keyboard());
    assert_eq!(
        confirm.claim_for("sysdeck-confirm"),
        super::Claim::Password
    );
    // It asks about a recording and makes none: it does not see the screen.
    assert!(!confirm.may_see_the_screen());
    assert!(!confirm.may_type_for_the_user());
    assert!(!confirm.may_lock());
    assert!(!confirm.may_take_the_keyboard_for_a_menu(super::BAR_MENU));
    assert!(!confirm.is_bar() && !confirm.is_notifier() && !confirm.is_sandboxed());
    assert!(confirm.is_session());
}

#[test]
fn the_portal_has_a_window_to_ask_in_and_nothing_more() {
    let portal = ClientState::portal();
    // Its window to choose is over the others and has the keyboard, like the password one.
    assert!(portal.may_draw_over());
    assert!(portal.may_take_the_keyboard());
    assert!(!portal.may_lock());
    assert!(!portal.is_bar());
    assert!(!portal.is_notifier());
}

#[test]
fn the_others_that_draw_over_cannot_see_the_screen() {
    for other in [
        ClientState::bar(),
        ClientState::agent(),
        ClientState::notifier(),
    ] {
        assert!(other.may_draw_over());
        assert!(!other.may_see_the_screen());
    }
}

#[test]
fn an_ordinary_program_may_do_none_of_what_the_session_ones_may() {
    let program = ClientState::default();
    assert!(!program.may_draw_over());
    assert!(!program.may_take_the_keyboard());
    assert!(!program.may_lock());
    assert!(!program.may_see_the_screen());
    assert!(!program.is_bar());
    assert!(!program.is_notifier());
    assert!(!program.is_gone());
}

#[test]
fn each_program_of_the_session_may_do_what_it_is_for() {
    // The bar and the notifications draw over the windows and do not take the keyboard to ask for
    // anything: only the menu of the bar does, while it is open (below).
    for shown in [ClientState::bar(), ClientState::notifier()] {
        assert!(shown.may_draw_over());
        assert!(!shown.may_take_the_keyboard());
        assert!(!shown.may_lock());
    }
    assert!(ClientState::bar().is_bar() && !ClientState::bar().is_notifier());
    assert!(ClientState::notifier().is_notifier() && !ClientState::notifier().is_bar());
    // The ones that ask the user something take the keyboard to themselves.
    for asking in [ClientState::agent(), ClientState::shot()] {
        assert!(asking.may_draw_over());
        assert!(asking.may_take_the_keyboard());
        assert!(!asking.may_lock());
        assert!(!asking.is_bar() && !asking.is_notifier());
    }
    // Only the locker locks, and it neither draws over nor takes the keys of a window.
    let locker = ClientState::locker();
    assert!(locker.may_lock());
    assert!(!locker.may_draw_over() && !locker.may_take_the_keyboard());
}

#[test]
fn the_recorder_sees_the_screen_and_draws_nothing() {
    let recorder = ClientState::recorder();
    assert!(recorder.may_see_the_screen());
    assert!(!recorder.may_draw_over());
    assert!(!recorder.may_take_the_keyboard());
    assert!(!recorder.may_lock());
}

#[test]
fn a_program_of_a_sandbox_is_known_and_may_do_none_of_what_the_session_does() {
    let sandboxed = ClientState::sandboxed();
    assert!(sandboxed.is_sandboxed());
    assert!(!ClientState::default().is_sandboxed());
    assert!(!ClientState::portal().is_sandboxed());
    assert!(!sandboxed.may_draw_over());
    assert!(!sandboxed.may_take_the_keyboard());
    assert!(!sandboxed.may_see_the_screen());
    assert!(!sandboxed.may_lock());
    assert!(!sandboxed.may_type_for_the_user());
    assert!(!sandboxed.is_bar() && !sandboxed.is_notifier());
}
