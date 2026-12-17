//! The edges: the headers that are not enough, the limits and the columns that are needed.

use super::*;

#[test]
fn the_formats_are_not_taken_for_each_other_by_half_a_header() {
    assert_eq!(detect(b"login_uri,x\n"), None);
    assert_eq!(detect(b"x,login_username\n"), None);
    assert_eq!(detect(b"url,name\n"), None);
    assert_eq!(detect(b"name,grouping\n"), None);
}

#[test]
fn the_biggest_file_is_read_and_the_limit_is_what_the_design_says() {
    assert_eq!(MAX_FILE, 67_108_864);
    let biggest = vec![b' '; MAX_FILE];
    let error = read(&biggest, Some(Format::BitwardenJson)).unwrap_err();
    assert!(matches!(error, Error::Malformed(_)), "{error:?}");
}

#[test]
fn a_csv_that_misses_one_of_the_columns_it_needs_is_an_error() {
    for header in ["type,x", "name,x"] {
        let text = format!("{header}\nlogin,y\n");
        assert!(
            read(text.as_bytes(), Some(Format::BitwardenCsv)).is_err(),
            "{header}"
        );
    }
    for header in ["url,x", "name,x"] {
        let text = format!("{header}\na,b\n");
        assert!(
            read(text.as_bytes(), Some(Format::LastPassCsv)).is_err(),
            "{header}"
        );
    }
}
