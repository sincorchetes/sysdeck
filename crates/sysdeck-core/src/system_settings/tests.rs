use super::*;

#[test]
fn a_host_name_is_words_of_letters_digits_and_dashes_separated_by_dots() {
    for good in ["tank", "my-laptop", "a", "web1.example.org", "A1"] {
        assert_eq!(hostname(good), Ok(()), "{good}");
    }
    let long_label = "a".repeat(64);
    let too_long = format!("{}.{}", "a".repeat(40), "b".repeat(30));
    for bad in [
        "",
        "-a",
        "a-",
        "a..b",
        ".a",
        "a.",
        "a b",
        "a_b",
        "caf\u{e9}",
        "a\nb",
        &long_label,
        &too_long,
    ] {
        assert_eq!(hostname(bad), Err(SettingError::Hostname), "{bad:?}");
    }
}

#[test]
fn the_pretty_name_may_be_anything_printable_and_short() {
    assert_eq!(pretty_hostname("Alvaro's laptop \u{1f4bb}"), Ok(()));
    assert_eq!(pretty_hostname(""), Ok(()), "empty clears it");
    assert_eq!(pretty_hostname("a\u{1b}b"), Err(SettingError::Pretty));
    assert_eq!(pretty_hostname(&"x".repeat(65)), Err(SettingError::Pretty));
}

#[test]
fn a_time_zone_is_a_name_of_the_database_and_never_a_path_out_of_it() {
    for good in [
        "UTC",
        "Europe/Madrid",
        "America/Argentina/Buenos_Aires",
        "Etc/GMT+1",
    ] {
        assert_eq!(timezone(good), Ok(()), "{good}");
    }
    for bad in [
        "",
        "/etc/passwd",
        "../../etc/passwd",
        "Europe//Madrid",
        "Europe/Madrid/",
        ".hidden",
        "a/b/c/d",
        "Europe/Mad rid",
        "Europe/Madrid\n",
    ] {
        assert_eq!(timezone(bad), Err(SettingError::Zone), "{bad:?}");
    }
}

#[test]
fn a_language_has_a_language_a_country_a_charset_and_a_modifier() {
    for good in [
        "en_US.UTF-8",
        "es_ES",
        "C",
        "POSIX",
        "C.UTF-8",
        "de_DE@euro",
        "es_ES.UTF-8@euro",
        "ast_ES",
    ] {
        assert_eq!(locale(good), Ok(()), "{good}");
    }
    for bad in [
        "",
        "en-US",
        "EN_us",
        "e_US",
        "en_US.",
        "en_US.UTF 8",
        "en_US;rm",
        "x".repeat(41).as_str(),
        "en_US\n",
    ] {
        assert_eq!(locale(bad), Err(SettingError::Locale), "{bad:?}");
    }
}

#[test]
fn a_keymap_is_a_plain_name() {
    for good in ["us", "es", "de-latin1", "br-abnt2", "dvorak.map"] {
        assert_eq!(keymap(good), Ok(()), "{good}");
    }
    for bad in [
        "",
        "-us",
        ".us",
        "u s",
        "../x",
        "us\n",
        "x".repeat(41).as_str(),
    ] {
        assert_eq!(keymap(bad), Err(SettingError::Keymap), "{bad:?}");
    }
}

#[test]
fn a_moment_is_told_in_utc() {
    assert_eq!(utc_text(0), "1970-01-01 00:00:00 UTC");
    assert_eq!(
        utc_text(951_782_400 * 1_000_000),
        "2000-02-29 00:00:00 UTC",
        "a leap day"
    );
    assert_eq!(
        utc_text(1_780_000_000 * 1_000_000),
        "2026-05-28 20:26:40 UTC"
    );
    assert_eq!(
        utc_text(4_102_444_799 * 1_000_000),
        "2099-12-31 23:59:59 UTC"
    );
    assert!(
        utc_text(u64::MAX).ends_with(" UTC"),
        "an absurd value is still a date, not a panic"
    );
}

#[test]
fn every_error_says_how_to_write_it() {
    for error in [
        SettingError::Hostname,
        SettingError::Pretty,
        SettingError::Zone,
        SettingError::Locale,
        SettingError::Keymap,
    ] {
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn a_date_is_its_day_counted_from_1970_and_the_day_is_that_date() {
    let known = [
        ((1970, 1, 1), 0),
        ((1969, 12, 31), -1),
        ((1970, 3, 1), 59),
        ((2000, 2, 29), 11_016),
        ((2000, 3, 1), 11_017),
        ((2024, 2, 29), 19_782),
        ((2026, 12, 28), 20_815),
        ((1900, 3, 1), -25_508),
        ((1600, 1, 1), -135_140),
    ];
    for ((year, month, day), days) in known {
        assert_eq!(
            days_from_civil(year, month, day),
            days,
            "{year}-{month}-{day}"
        );
        assert_eq!(civil_from_days(days), (year, month, day), "{days}");
    }
}

#[test]
fn every_day_goes_to_a_date_and_back_and_no_number_makes_it_panic() {
    for days in (-800_000..800_000).step_by(37) {
        let (year, month, day) = civil_from_days(days);
        assert!(
            (1..=12).contains(&month) && (1..=31).contains(&day),
            "{days}"
        );
        assert_eq!(days_from_civil(year, month, day), days);
    }
    for days in [i64::MIN, i64::MAX] {
        let _ = civil_from_days(days);
    }
    for year in [i64::MIN, i64::MAX] {
        let _ = days_from_civil(year, 1, 1);
        let _ = days_from_civil(year, u32::MAX, u32::MAX);
    }
}
