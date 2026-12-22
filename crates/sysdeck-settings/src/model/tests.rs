use super::*;

#[test]
fn the_rows_are_the_choices_then_one_for_each_indicator_and_then_each_module() {
    let mut expected = vec![
        Row::Profile,
        Row::Icons,
        Row::TrayPosition,
        Row::TrayOverlay,
        Row::IndicatorsPlace,
    ];
    expected.extend(Indicator::ALL.map(Row::Indicator));
    expected.extend(ClipboardRow::ALL.map(Row::Clipboard));
    expected.extend([Row::PrintingTitles, Row::BackupTrouble, Row::BackupSuccess]);
    expected.extend(WallpaperRow::ALL.map(Row::Wallpaper));
    assert_eq!(Row::all(0), expected);
    expected.extend([Row::Module(0), Row::Module(1)]);
    assert_eq!(Row::all(2), expected);
}

#[test]
fn an_indicator_and_its_place_are_changed_in_the_configuration() {
    let mut config = Config::default();
    Change::Indicator {
        which: Indicator::Sound,
        on: false,
    }
    .apply(&mut config);
    Change::IndicatorsPlace(TrayPosition::Left).apply(&mut config);
    assert!(!config.bar_indicators.is_on(Indicator::Sound));
    assert!(config.bar_indicators.is_on(Indicator::Wifi));
    assert_eq!(config.bar_indicators.place(), TrayPosition::Left);
}

#[test]
fn a_row_and_its_line_are_each_others_inverse_and_the_title_is_no_row() {
    for row in Row::all(3) {
        assert_eq!(Row::at_line(row.line(), 3), Some(row));
    }
    assert_eq!(
        Row::at_line(lines_before_modules() - 1, 3),
        None,
        "the title of the modules"
    );
    assert_eq!(
        Row::at_line(lines_before_modules() + 3, 3),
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

#[test]
fn the_printing_row_changes_only_whether_a_notice_says_the_name() {
    let mut config = Config::default();
    Change::PrintingTitles(true).apply(&mut config);
    let mut expected = Config::default();
    expected.printing.show_titles = Some(true);
    assert_eq!(config, expected);
}

#[test]
fn the_rows_of_the_backups_change_only_what_the_notices_tell() {
    let mut config = Config::default();
    assert!(config.backup_notices.trouble() && !config.backup_notices.success());
    Change::BackupTrouble(false).apply(&mut config);
    Change::BackupSuccess(true).apply(&mut config);
    let mut expected = Config::default();
    expected.backup_notices.trouble = Some(false);
    expected.backup_notices.success = Some(true);
    assert_eq!(config, expected);
}
