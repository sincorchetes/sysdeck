use jiff::civil::date;

use super::*;

fn open_on(day: Date) -> Calendar {
    let mut calendar = Calendar::default();
    calendar.open(day);
    calendar
}

fn press(calendar: &mut Calendar, codes: &[KeyCode]) {
    for code in codes {
        calendar.handle_key(*code);
    }
}

#[test]
fn it_opens_on_the_month_of_today_and_closes_with_the_keys_that_go_back() {
    let mut calendar = open_on(date(2026, 12, 9));

    assert!(calendar.is_open());
    assert_eq!(calendar.month(), Some(date(2026, 12, 1)));
    assert_eq!(calendar.today_in_month(), Some(9));

    for code in [KeyCode::Esc, KeyCode::Enter, KeyCode::Char('q')] {
        calendar.open(date(2026, 12, 9));
        calendar.handle_key(code);
        assert!(!calendar.is_open(), "{code:?}");
    }
}

#[test]
fn the_arrows_go_to_the_months_and_years_before_and_after() {
    let mut calendar = open_on(date(2026, 12, 9));

    press(&mut calendar, &[KeyCode::Right]);
    assert_eq!(calendar.month(), Some(date(2027, 1, 1)), "past the year");
    press(&mut calendar, &[KeyCode::Left, KeyCode::Left]);
    assert_eq!(calendar.month(), Some(date(2026, 11, 1)));
    press(&mut calendar, &[KeyCode::Down]);
    assert_eq!(calendar.month(), Some(date(2027, 11, 1)));
    press(&mut calendar, &[KeyCode::Up, KeyCode::Up]);
    assert_eq!(calendar.month(), Some(date(2025, 11, 1)));
    press(&mut calendar, &[KeyCode::Char('l'), KeyCode::Char('j')]);
    assert_eq!(calendar.month(), Some(date(2026, 12, 1)));
}

#[test]
fn t_comes_back_to_today_and_today_is_only_marked_in_its_month() {
    let mut calendar = open_on(date(2026, 12, 9));
    press(&mut calendar, &[KeyCode::Right]);
    assert_eq!(calendar.today_in_month(), None);

    press(&mut calendar, &[KeyCode::Char('t')]);

    assert_eq!(calendar.month(), Some(date(2026, 12, 1)));
    assert_eq!(calendar.today_in_month(), Some(9));
}

#[test]
fn it_stays_put_at_the_end_of_the_calendar_and_other_keys_do_nothing() {
    let mut calendar = open_on(date(9999, 12, 1));

    press(
        &mut calendar,
        &[KeyCode::Right, KeyCode::Down, KeyCode::Char('x')],
    );

    assert!(calendar.is_open());
    assert_eq!(calendar.month(), Some(date(9999, 12, 1)));
}

#[test]
fn a_month_is_laid_out_from_monday_with_the_iso_number_of_each_week() {
    // December 2026 starts on a Tuesday and has 31 days.
    let weeks = open_on(date(2026, 12, 9)).weeks();

    assert_eq!(weeks.len(), WEEK_ROWS);
    assert_eq!(weeks[0].number, Some(49));
    assert_eq!(
        weeks[0].days,
        [None, Some(1), Some(2), Some(3), Some(4), Some(5), Some(6)]
    );
    assert_eq!(weeks[4].days[3], Some(31));
    assert_eq!(weeks[4].days[4], None);
    assert_eq!(weeks[5].number, None, "a row with no days has no week");
}

#[test]
fn the_first_days_of_january_can_belong_to_the_last_week_of_the_year_before() {
    // 2027 starts on a Friday, which is in week 53 of 2026.
    let weeks = open_on(date(2027, 1, 20)).weeks();

    assert_eq!(weeks[0].number, Some(53));
    assert_eq!(weeks[1].number, Some(1));
}

#[test]
fn a_february_of_four_weeks_leaves_the_last_rows_empty() {
    // February 2027 starts on a Monday and has 28 days.
    let weeks = open_on(date(2027, 2, 1)).weeks();

    assert_eq!(weeks[0].days[0], Some(1));
    assert_eq!(weeks[3].days[6], Some(28));
    assert!(weeks[4].days.iter().all(Option::is_none));
}
