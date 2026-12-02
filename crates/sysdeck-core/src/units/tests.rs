use super::*;

fn listed(name: &str, active: &str) -> Listed {
    Listed {
        name: name.into(),
        description: format!("The {name}"),
        load: "loaded".into(),
        active: active.into(),
        sub: "running".into(),
    }
}

#[test]
fn only_plain_service_and_timer_names_are_unit_names() {
    for good in [
        "sshd.service",
        "getty@tty1.service",
        "fstrim.timer",
        "a\\x2db.service",
    ] {
        assert!(is_unit_name(good), "{good}");
    }
    for bad in [
        "",
        "sshd",
        "a b.service",
        "../x.service",
        "x.service\n",
        "x.socket",
        &format!("{}.service", "a".repeat(300)),
    ] {
        assert!(!is_unit_name(bad), "{bad:?}");
    }
}

#[test]
fn what_a_unit_says_is_cleaned_and_bounded() {
    assert_eq!(clean("a\u{1b}[2Jb"), "a?[2Jb");
    assert_eq!(clean(&"x".repeat(500)).len(), 200);
}

#[test]
fn loaded_and_installed_services_make_one_list_failed_first_then_active() {
    let loaded = vec![
        listed("b.service", "active"),
        listed("a.service", "inactive"),
        listed("c.service", "failed"),
        listed("x.socket", "active"),
    ];
    let files = vec![
        (
            "/etc/systemd/system/b.service".to_owned(),
            "enabled".to_owned(),
        ),
        (
            "/usr/lib/systemd/system/z.service".to_owned(),
            "disabled".to_owned(),
        ),
        (
            "/usr/lib/systemd/system/bad name.service".to_owned(),
            "enabled".to_owned(),
        ),
    ];
    let entries = merge(loaded, files);
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["c.service", "b.service", "a.service", "z.service"]);
    assert!(entries[1].is_enabled());
    assert_eq!(entries[3].load, "not-loaded");
    assert_eq!(entries[3].enabled.as_deref(), Some("disabled"));
    assert_eq!(entries[0].enabled, None, "a unit with no file");
}

#[test]
fn a_masked_unit_is_told_and_the_list_is_bounded() {
    let files = vec![(
        "/etc/systemd/system/m.service".to_owned(),
        "masked".to_owned(),
    )];
    assert!(merge(vec![], files)[0].is_masked());
    let many: Vec<Listed> = (0..MAX_UNITS + 10)
        .map(|n| listed(&format!("s{n}.service"), "active"))
        .collect();
    assert_eq!(merge(many, vec![]).len(), MAX_UNITS);
}

#[test]
fn masking_and_disabling_are_asked_to_confirm() {
    assert!(Enablement::Mask.needs_confirmation());
    assert!(Enablement::Disable.needs_confirmation());
    assert!(!Enablement::Enable.needs_confirmation());
    assert!(!Enablement::Unmask.needs_confirmation());
}

#[test]
fn the_current_target_is_the_furthest_usual_one_that_is_active() {
    let active = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        current_target(&active(&[
            "multi-user.target",
            "graphical.target",
            "sysinit.target"
        ]))
        .as_deref(),
        Some("graphical.target")
    );
    assert_eq!(
        current_target(&active(&["multi-user.target", "basic.target"])).as_deref(),
        Some("multi-user.target")
    );
    assert_eq!(
        current_target(&active(&["rescue.target"])).as_deref(),
        Some("rescue.target")
    );
    assert_eq!(current_target(&active(&["basic.target"])), None);
    assert_eq!(current_target(&[]), None);
}
