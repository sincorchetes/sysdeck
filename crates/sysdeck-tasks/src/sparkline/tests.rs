use super::*;

#[test]
fn no_readings_is_all_blank() {
    assert_eq!(draw(&[], 4, 1), "    ");
}

#[test]
fn each_reading_is_a_bar_scaled_to_the_highest() {
    assert_eq!(draw(&[10.0, 50.0, 100.0], 3, 1), "▂▅█");
}

#[test]
fn a_reading_of_nothing_is_blank_not_the_smallest_bar() {
    assert_eq!(draw(&[0.0, 50.0, 100.0], 3, 1), " ▅█");
    assert_eq!(draw(&[0.0, 0.0, 0.0], 3, 1), "   ");
}

#[test]
fn what_the_number_shows_as_zero_is_blank_too() {
    assert_eq!(draw(&[0.04, 0.049], 2, 1), "  ");
    assert_eq!(
        draw(&[0.05], 1, 1),
        "▁",
        "from a twentieth on there is a bar"
    );
}

#[test]
fn fewer_readings_than_the_width_leave_the_left_blank_and_the_newest_at_the_right() {
    assert_eq!(draw(&[100.0, 50.0], 5, 1), "   █▅");
}

#[test]
fn only_the_newest_readings_that_fit_are_drawn() {
    let values = [100.0, 100.0, 5.0, 5.0];

    assert_eq!(draw(&values, 2, 1), "▅▅", "the two old readings are out");
}

#[test]
fn a_stretch_shows_its_highest_reading() {
    // Two readings to a bar: 10 and 100 together, then 0 and 0.
    assert_eq!(draw(&[10.0, 100.0, 0.0, 0.0], 2, 2), "█ ");
    assert_eq!(draw(&[10.0, 100.0, 5.0, 0.0], 2, 2), "█▁");
}

#[test]
fn the_stretches_count_back_from_the_newest_so_the_oldest_may_be_a_short_one() {
    // Three readings, two to a bar: the newest two, and the one left over.
    assert_eq!(draw(&[100.0, 0.0, 0.0], 2, 2), "█ ");
    assert_eq!(draw(&[100.0, 5.0, 5.0], 2, 2), "█▁");
}

#[test]
fn a_quiet_unit_is_not_stretched_to_look_busy() {
    let quiet = draw(&[0.1, 0.2, 0.1], 3, 1);

    assert!(quiet.chars().all(|c| c == '▁'), "{quiet}");
}

#[test]
fn a_unit_over_the_floor_is_scaled_to_its_own_peak() {
    assert_eq!(draw(&[25.0, 50.0], 2, 1), "▅█");
}

#[test]
fn a_bucket_of_zero_is_treated_as_one() {
    assert_eq!(draw(&[100.0, 0.0], 2, 0), "█ ");
}

#[test]
fn a_negative_or_silly_reading_stays_inside_the_bars() {
    let drawn = draw(&[-5.0, 1e9], 2, 1);

    assert_eq!(drawn.chars().count(), 2);
    assert!(drawn.chars().all(|c| c == ' ' || BARS.contains(&c)));
}

#[test]
fn the_width_is_always_the_width() {
    for readings in [0, 1, 7, 40, 500] {
        let values = vec![42.0; readings];
        assert_eq!(draw(&values, 16, 10).chars().count(), 16, "{readings}");
    }
}
