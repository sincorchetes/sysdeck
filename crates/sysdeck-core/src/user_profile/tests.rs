use super::*;

fn profile(name: &str) -> UserProfile {
    UserProfile {
        name: name.into(),
        system: Some("balanced".into()),
        ..UserProfile::default()
    }
}

#[test]
fn a_profile_needs_a_plain_name_and_at_least_one_thing_to_set() {
    assert_eq!(profile("Travel").check(), Ok(()));
    for bad in ["", " x", "x ", "a\nb", "a\u{1b}b", &"x".repeat(33)] {
        assert_eq!(profile(bad).check(), Err(ProfileError::Name), "{bad:?}");
    }
    let nothing = UserProfile {
        name: "Nothing".into(),
        ..UserProfile::default()
    };
    assert_eq!(nothing.check(), Err(ProfileError::Empty));
    let unknown = UserProfile {
        system: Some("turbo".into()),
        ..nothing
    };
    assert_eq!(
        unknown.check(),
        Err(ProfileError::Empty),
        "an unknown key sets nothing"
    );
}

#[test]
fn what_is_set_is_read_by_the_fixed_lists() {
    let all = UserProfile {
        name: "All".into(),
        system: Some("power-save".into()),
        usb_autosuspend: Some(true),
        sata_link_power: Some(false),
        charge: Some("limit-80".into()),
    };
    assert_eq!(all.system_profile(), Some(Profile::PowerSave));
    assert_eq!(all.charge_mode(), Some(Mode::Limit80));
    assert!(!all.is_empty());
}

#[test]
fn a_file_is_cleaned_of_what_cannot_be_right() {
    let mut odd = profile("Odd");
    odd.charge = Some("force-discharge".into());
    let kept = sanitized(vec![
        profile("A"),
        profile("A"),
        profile(""),
        odd,
        UserProfile::default(),
    ]);
    let names: Vec<_> = kept.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["A", "Odd"]);
    assert_eq!(kept[1].charge, None, "a mode that is not one is taken out");
}

#[test]
fn only_so_many_profiles_are_kept() {
    let many: Vec<_> = (0..20).map(|n| profile(&format!("p{n}"))).collect();
    assert_eq!(sanitized(many).len(), MAX_PROFILES);
}

#[test]
fn saving_refuses_a_name_in_use_and_a_full_list_but_lets_an_edit_keep_its_name() {
    let existing: Vec<_> = (0..MAX_PROFILES)
        .map(|n| profile(&format!("p{n}")))
        .collect();
    assert_eq!(
        can_save(&existing, None, &profile("p1")),
        Err(SaveError::Taken)
    );
    assert_eq!(
        can_save(&existing, None, &profile("new")),
        Err(SaveError::Full)
    );
    assert_eq!(can_save(&existing, Some("p1"), &profile("p1")), Ok(()));
    assert_eq!(can_save(&existing, Some("p1"), &profile("renamed")), Ok(()));
    assert_eq!(
        can_save(&existing, Some("p1"), &profile("p2")),
        Err(SaveError::Taken)
    );
    assert_eq!(
        can_save(&[], None, &profile("")),
        Err(SaveError::Invalid(ProfileError::Name))
    );
}

#[test]
fn a_profile_goes_through_toml_as_it_is_written() {
    let text = toml::to_string(&profile("Travel")).unwrap();
    assert_eq!(text, "name = \"Travel\"\nsystem = \"balanced\"\n");
    assert_eq!(
        toml::from_str::<UserProfile>(&text).unwrap(),
        profile("Travel")
    );
}
