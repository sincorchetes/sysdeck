use super::*;

#[test]
fn a_unit_kind_is_the_end_of_its_name() {
    assert_eq!(UnitKind::of("sshd.service"), Some(UnitKind::Service));
    assert_eq!(UnitKind::of("session-2.scope"), Some(UnitKind::Scope));
    assert_eq!(UnitKind::of("user.slice"), Some(UnitKind::Slice));
    assert_eq!(UnitKind::of("sshd.socket"), None);
    assert_eq!(UnitKind::of("service"), None);
}

#[test]
fn every_action_has_its_own_name() {
    let names: Vec<&str> = UnitAction::ALL.iter().map(|a| a.name()).collect();
    assert_eq!(
        names,
        ["restart", "reload", "stop", "freeze", "thaw", "kill"]
    );
}

#[test]
fn only_what_interrupts_something_asks_for_confirmation() {
    for action in UnitAction::ALL {
        let harmless = matches!(action, UnitAction::Thaw | UnitAction::Reload);
        assert_eq!(action.needs_confirmation(), !harmless, "{action:?}");
    }
}

#[test]
fn a_service_is_offered_everything() {
    for action in UnitAction::ALL {
        assert!(action.offered_for(UnitKind::Service), "{action:?}");
    }
}

#[test]
fn a_scope_has_no_main_process_to_restart_or_reload() {
    for action in UnitAction::ALL {
        let offered = !matches!(action, UnitAction::Restart | UnitAction::Reload);
        assert_eq!(action.offered_for(UnitKind::Scope), offered, "{action:?}");
    }
}

#[test]
fn a_slice_can_only_be_frozen_thawed_or_signalled_never_stopped() {
    for action in UnitAction::ALL {
        let offered = matches!(
            action,
            UnitAction::Freeze | UnitAction::Thaw | UnitAction::Kill
        );
        assert_eq!(action.offered_for(UnitKind::Slice), offered, "{action:?}");
    }
}

#[test]
fn what_systemd_answers_means_what_the_user_needs_to_know() {
    let fdo_error = |e| Error::FDO(Box::new(e));
    assert_eq!(
        error_of(fdo_error(fdo::Error::AccessDenied("x".into()))),
        UnitError::Denied
    );
    assert_eq!(
        error_of(fdo_error(fdo::Error::InteractiveAuthorizationRequired(
            "x".into()
        ))),
        UnitError::Denied
    );
    for other in [
        fdo_error(fdo::Error::Failed("boom".into())),
        Error::Failure("odd".into()),
    ] {
        let text = other.to_string();
        assert_eq!(error_of(other), UnitError::Failed(text));
    }
}

#[test]
fn every_failure_explains_itself() {
    let cases = [
        (
            UnitError::NotOffered,
            "that does not apply to this kind of unit",
        ),
        (UnitError::Gone, "the unit is gone"),
        (UnitError::Denied, "the authorization was refused"),
        (
            UnitError::Failed("boom".into()),
            "systemd could not do it: boom",
        ),
    ];
    for (error, want) in cases {
        assert_eq!(error.to_string(), want);
    }
}
