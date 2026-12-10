use super::*;

/// The return codes of `_pam_types.h` of Linux-PAM read when this was written, by value, with
/// their names. Not every code of the header: those that are not here are told by the test of
/// codes that no table names.
pub(crate) const KNOWN: [(i32, &str); 22] = [
    (1, "OPEN_ERR"),
    (2, "SYMBOL_ERR"),
    (3, "SERVICE_ERR"),
    (4, "SYSTEM_ERR"),
    (5, "BUF_ERR"),
    (6, "PERM_DENIED"),
    (7, "AUTH_ERR"),
    (8, "CRED_INSUFFICIENT"),
    (9, "AUTHINFO_UNAVAIL"),
    (10, "USER_UNKNOWN"),
    (11, "MAXTRIES"),
    (12, "NEW_AUTHTOK_REQD"),
    (13, "ACCT_EXPIRED"),
    (14, "SESSION_ERR"),
    (15, "CRED_UNAVAIL"),
    (16, "CRED_EXPIRED"),
    (17, "CRED_ERR"),
    (19, "CONV_ERR"),
    (20, "AUTHTOK_ERR"),
    (26, "ABORT"),
    (30, "CONV_AGAIN"),
    (31, "INCOMPLETE"),
];

fn kind(step: Step, code: i32) -> Kind {
    Failure::check(step, code).unwrap_err().kind()
}

#[test]
fn zero_is_a_success_in_every_step() {
    assert_eq!(Failure::check(Step::Authenticate, 0), Ok(()));
    assert_eq!(Failure::check(Step::Session, 0), Ok(()));
    assert_eq!(AccountFailure::check(0), Ok(()));
}

#[test]
fn only_the_authentication_can_reject_and_only_for_these_four_codes() {
    for (code, name) in KNOWN {
        let wanted = match name {
            "AUTH_ERR" | "USER_UNKNOWN" | "MAXTRIES" | "PERM_DENIED" => Kind::Rejected,
            "ABORT" => Kind::Aborted,
            _ => Kind::Unavailable,
        };
        assert_eq!(kind(Step::Authenticate, code), wanted, "{name}");
    }
}

#[test]
fn a_session_is_never_rejected() {
    for (code, name) in KNOWN {
        let wanted = if name == "ABORT" {
            Kind::Aborted
        } else {
            Kind::Unavailable
        };
        assert_eq!(kind(Step::Session, code), wanted, "{name}");
    }
}

#[test]
fn starting_is_never_rejected() {
    for (code, name) in KNOWN {
        let wanted = if name == "ABORT" {
            Kind::Aborted
        } else {
            Kind::Unavailable
        };
        assert_eq!(kind(Step::Start, code), wanted, "{name}");
    }
}

#[test]
fn an_unavailable_failure_of_ours_keeps_the_code_to_log() {
    let failure = Failure::unavailable(4);
    assert_eq!((failure.kind(), failure.code()), (Kind::Unavailable, 4));
}

#[test]
fn an_unknown_user_and_a_wrong_password_are_the_same_failure() {
    let wrong = Failure::check(Step::Authenticate, 7).unwrap_err();
    let unknown = Failure::check(Step::Authenticate, 10).unwrap_err();
    assert_eq!(wrong.kind(), unknown.kind());
    assert_eq!(wrong.to_string(), unknown.to_string());
}

#[test]
fn a_code_that_is_not_known_is_unavailable_and_never_a_success_or_a_rejection() {
    for code in [-1, 18, 21, 27, 100, i32::MAX, i32::MIN] {
        assert_eq!(kind(Step::Authenticate, code), Kind::Unavailable, "{code}");
        assert_eq!(kind(Step::Session, code), Kind::Unavailable, "{code}");
        assert_eq!(
            AccountFailure::check(code).unwrap_err().kind(),
            AccountKind::Unavailable
        );
    }
}

#[test]
fn the_account_is_told_apart_only_after_the_user_is_in() {
    let kind = |code| AccountFailure::check(code).unwrap_err().kind();
    assert_eq!(kind(12), AccountKind::MustChangePassword);
    assert_eq!(kind(13), AccountKind::Expired);
    for denied in [6, 7, 10] {
        assert_eq!(kind(denied), AccountKind::Denied, "{denied}");
    }
    assert_eq!(kind(26), AccountKind::Aborted);
    // The ones of the authentication that are not for the account.
    assert_eq!(kind(11), AccountKind::Unavailable);
    assert_eq!(kind(4), AccountKind::Unavailable);
}

#[test]
fn the_raw_code_is_kept_for_the_journal() {
    assert_eq!(Failure::check(Step::Authenticate, 7).unwrap_err().code(), 7);
    assert_eq!(Failure::check(Step::Session, 14).unwrap_err().code(), 14);
    assert_eq!(AccountFailure::check(13).unwrap_err().code(), 13);
}

#[test]
fn each_kind_says_what_happened() {
    let shown = |step, code| Failure::check(step, code).unwrap_err().to_string();
    assert_eq!(shown(Step::Authenticate, 7), "login rejected");
    assert_eq!(
        shown(Step::Session, 4),
        "the login service is not available"
    );
    assert_eq!(shown(Step::Session, 26), "the login was aborted");

    let shown = |code| AccountFailure::check(code).unwrap_err().to_string();
    assert_eq!(shown(12), "the password must be changed");
    assert_eq!(shown(13), "the account has expired");
    assert_eq!(shown(6), "the account may not log in");
    assert_eq!(shown(4), "the login service is not available");
    assert_eq!(shown(26), "the login was aborted");
}

#[test]
fn what_is_shown_never_has_the_code_in_it() {
    let shown = |code, step| Failure::check(step, code).unwrap_err().to_string();
    for (code, _) in KNOWN {
        for text in [
            shown(code, Step::Authenticate),
            shown(code, Step::Session),
            AccountFailure::check(code).unwrap_err().to_string(),
        ] {
            assert!(!text.chars().any(|c| c.is_ascii_digit()), "{code}: {text}");
        }
    }
}
