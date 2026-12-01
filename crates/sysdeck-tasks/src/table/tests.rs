use super::*;

fn cells(name: &str) -> Cells {
    [name, "1.0%", "2.0 KiB", "3", "-", "-", "-", "-"].map(String::from)
}

#[test]
fn the_name_takes_what_the_numbers_leave() {
    // 7 + 10 + 6 + 4 * 11 plus seven gaps of 2.
    assert_eq!(name_width(100), 100 - 81);
    assert_eq!(name_width(80), 12);
}

#[test]
fn the_name_never_gets_narrower_than_the_minimum() {
    assert_eq!(name_width(0), MIN_NAME);
    assert_eq!(name_width(40), MIN_NAME);
}

#[test]
fn a_row_pads_the_name_and_right_aligns_the_numbers() {
    let got = line(8, &cells("sshd"));
    assert_eq!(
        got,
        "sshd         1.0%     2.0 KiB       3            -            -            -            -"
    );
}

#[test]
fn every_row_of_a_width_is_as_long_as_the_others() {
    let a = line(20, &cells("a"));
    let b = line(20, &cells("a-much-longer-name"));
    assert_eq!(a.chars().count(), b.chars().count());
    assert_eq!(a.chars().count(), 20 + 81);
}

#[test]
fn a_long_name_is_cut_with_an_ellipsis() {
    assert_eq!(fit("abcdefghij", 6), "abcde…");
    assert_eq!(fit("abcdef", 6), "abcdef");
    assert_eq!(fit("abc", 6), "abc   ");
}

#[test]
fn cutting_counts_characters_not_bytes() {
    assert_eq!(fit("ñandú-service", 5), "ñand…");
}

#[test]
fn the_name_of_a_table_with_other_columns_takes_what_they_leave() {
    // Two columns of 5 and 8 plus two gaps of 2.
    assert_eq!(name_width_for(100, &[5, 8]), 100 - 17);
    assert_eq!(name_width_for(10, &[5, 8]), MIN_NAME);
}

#[test]
fn the_columns_of_a_row_come_apart_so_each_can_have_a_style() {
    let cells = ["sshd", "1.0%", "x"].map(String::from);

    let parts = columns(6, &cells, &[6, 3]);

    assert_eq!(parts, ["sshd  ", "    1.0%", "    x"]);
    assert_eq!(parts.concat().chars().count(), 6 + 2 + 6 + 2 + 3);
}

#[test]
fn joined_they_are_the_row_the_services_draw() {
    assert_eq!(
        columns(8, &cells("sshd"), &WIDTHS).concat(),
        line(8, &cells("sshd"))
    );
}
