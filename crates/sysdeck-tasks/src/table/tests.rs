use super::*;

fn cells(name: &str) -> Cells {
    [name, "1.0%", "2.0 KiB", "3", "-", "-"].map(String::from)
}

#[test]
fn the_name_takes_what_the_numbers_leave() {
    // 7 + 10 + 6 + 10 + 10 plus five gaps of 2.
    assert_eq!(name_width(100), 100 - 53);
    assert_eq!(name_width(65), 12);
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
        "sshd         1.0%     2.0 KiB       3           -           -"
    );
}

#[test]
fn every_row_of_a_width_is_as_long_as_the_others() {
    let a = line(20, &cells("a"));
    let b = line(20, &cells("a-much-longer-name"));
    assert_eq!(a.chars().count(), b.chars().count());
    assert_eq!(a.chars().count(), 20 + 53);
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
