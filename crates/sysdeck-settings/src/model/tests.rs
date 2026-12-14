use super::*;

#[test]
fn the_rows_are_the_four_choices_and_then_each_module() {
    assert_eq!(
        Row::all(2),
        [
            Row::Profile,
            Row::Icons,
            Row::TrayPosition,
            Row::TrayOverlay,
            Row::Module(0),
            Row::Module(1)
        ]
    );
    assert_eq!(Row::all(0).len(), 4);
}

#[test]
fn a_row_and_its_line_are_each_others_inverse_and_the_title_is_no_row() {
    for row in Row::all(3) {
        assert_eq!(Row::at_line(row.line(), 3), Some(row));
    }
    assert_eq!(
        Row::at_line(LINES_BEFORE_MODULES - 1, 3),
        None,
        "the title of the modules"
    );
    assert_eq!(
        Row::at_line(LINES_BEFORE_MODULES + 3, 3),
        None,
        "past the last"
    );
}

#[test]
fn the_profiles_are_gone_through_in_order_and_round() {
    let mut profile = Profile::Mocha;
    let mut seen = vec![profile];
    for _ in 0..Profile::ALL.len() {
        profile = next_profile(profile);
        seen.push(profile);
    }
    assert_eq!(seen.first(), seen.last());
    assert_eq!(seen[1], Profile::Latte);
}

#[test]
fn a_change_says_what_it_is_in_the_configuration() {
    let mut config = Config::default();
    Change::Profile(Profile::Gruvbox).apply(&mut config);
    Change::AsciiIcons(true).apply(&mut config);
    Change::Module {
        id: "vpn".into(),
        on: false,
    }
    .apply(&mut config);
    Change::TrayPosition(TrayPosition::Center).apply(&mut config);
    Change::TrayOverlay(35).apply(&mut config);
    assert_eq!(config.bar_tray.position(), TrayPosition::Center);
    assert_eq!(config.bar_tray.overlay(), 35);
    assert_eq!(config.profile.as_deref(), Some("gruvbox"));
    assert_eq!(config.ascii_icons, Some(true));
    assert!(!config.is_enabled("vpn"));
    Change::Module {
        id: "vpn".into(),
        on: true,
    }
    .apply(&mut config);
    assert!(config.is_enabled("vpn"));
}
