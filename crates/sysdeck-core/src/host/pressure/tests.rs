use super::*;

const IO: &str = "some avg10=90.23 avg60=89.74 avg300=87.17 total=8151588174\nfull avg10=84.10 avg60=84.06 avg300=78.99 total=7596550818\n";

fn averages(ten: f64, minute: f64, five: f64) -> Averages {
    Averages {
        ten_seconds: ten,
        minute,
        five_minutes: five,
    }
}

#[test]
fn both_lines_are_read_with_their_three_averages() {
    assert_eq!(
        parse(IO).unwrap(),
        Stall {
            some: averages(90.23, 89.74, 87.17),
            full: Some(averages(84.10, 84.06, 78.99)),
        }
    );
}

#[test]
fn a_kernel_that_only_says_some_gives_no_full() {
    let stall = parse("some avg10=2.38 avg60=2.05 avg300=2.79 total=212533747\n").unwrap();

    assert_eq!(stall.some, averages(2.38, 2.05, 2.79));
    assert_eq!(stall.full, None);
}

#[test]
fn the_order_of_the_lines_and_the_fields_does_not_matter() {
    let text = "full avg300=3 avg60=2 avg10=1 total=0\nsome avg60=5 total=9 avg10=4 avg300=6\n";

    let stall = parse(text).unwrap();

    assert_eq!(stall.some, averages(4.0, 5.0, 6.0));
    assert_eq!(stall.full, Some(averages(1.0, 2.0, 3.0)));
}

#[test]
fn a_line_that_is_neither_some_nor_full_is_ignored() {
    let text = "some avg10=1 avg60=1 avg300=1 total=0\nsomething else entirely\n";

    assert!(parse(text).is_ok());
}

#[test]
fn a_file_without_a_some_line_is_refused() {
    assert!(parse("").unwrap_err().contains("some"));
    assert!(
        parse("full avg10=1 avg60=1 avg300=1 total=0")
            .unwrap_err()
            .contains("some")
    );
}

#[test]
fn an_average_that_is_missing_or_not_a_number_is_named() {
    assert!(
        parse("some avg60=1 avg300=1")
            .unwrap_err()
            .contains("avg10")
    );
    assert!(
        parse("some avg10=1 avg300=1")
            .unwrap_err()
            .contains("avg60")
    );
    assert!(
        parse("some avg10=1 avg60=1")
            .unwrap_err()
            .contains("avg300")
    );
    assert!(
        parse("some avg10=lots avg60=1 avg300=1")
            .unwrap_err()
            .contains("avg10")
    );
}
