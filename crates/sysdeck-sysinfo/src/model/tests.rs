use super::*;

#[test]
fn a_line_of_the_kernel_is_one_of_four_states() {
    for (line, status) in [
        ("Not affected", Status::NotAffected),
        ("Mitigation: PTI", Status::Mitigated),
        (
            "Mitigation: Retpolines; IBPB: conditional",
            Status::Mitigated,
        ),
        ("Vulnerable", Status::Vulnerable),
        (
            "Vulnerable: Clear CPU buffers attempted, no microcode",
            Status::Vulnerable,
        ),
        ("Processor vulnerable", Status::Vulnerable),
        ("Unknown: No mitigations", Status::Unknown),
        ("something new", Status::Unknown),
        ("", Status::Unknown),
    ] {
        assert_eq!(Status::of(line), status, "{line:?}");
    }
}

#[test]
fn a_text_from_a_file_is_cleaned_and_bounded() {
    assert_eq!(clean("tank"), "tank");
    assert_eq!(clean("a\u{1b}[2Jb"), "a?[2Jb");
    assert_eq!(clean(&"x".repeat(1000)).len(), MAX_TEXT);
}

#[test]
fn the_mitigations_are_off_only_when_the_word_off_is_among_them() {
    let with = |arg: &str| Info {
        mitigations_arg: Some(arg.into()),
        ..Info::default()
    };
    assert!(with("off").mitigations_off());
    assert!(!with("auto,nosmt").mitigations_off());
    assert!(with("off,nosmt").mitigations_off());
    assert!(!Info::default().mitigations_off());
}

#[test]
fn the_weaknesses_are_counted_by_state() {
    let v = |status| Vulnerability {
        name: "x".into(),
        status,
        detail: String::new(),
    };
    let info = Info {
        vulnerabilities: vec![
            v(Status::Mitigated),
            v(Status::Mitigated),
            v(Status::Vulnerable),
        ],
        ..Info::default()
    };
    assert_eq!(info.count(Status::Mitigated), 2);
    assert_eq!(info.count(Status::Vulnerable), 1);
    assert_eq!(info.count(Status::NotAffected), 0);
}
