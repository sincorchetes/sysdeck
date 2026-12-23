use super::*;

#[test]
fn each_unit_starts_where_it_should_and_not_before() {
    let at = |seconds: u64| age(1000, 1000 + seconds);
    assert_eq!(at(0), Age::Now);
    assert_eq!(at(59), Age::Now);
    assert_eq!(at(60), Age::Minutes(1));
    assert_eq!(at(119), Age::Minutes(1));
    assert_eq!(at(3599), Age::Minutes(59));
    assert_eq!(at(3600), Age::Hours(1));
    assert_eq!(at(86_399), Age::Hours(23));
    assert_eq!(at(86_400), Age::Days(1));
    assert_eq!(at(86_400 * 40), Age::Days(40));
}

#[test]
fn a_pass_from_the_future_is_one_made_now() {
    assert_eq!(age(2000, 1000), Age::Now);
    assert_eq!(age(u64::MAX, 0), Age::Now);
}
