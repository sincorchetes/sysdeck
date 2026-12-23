use super::*;

#[test]
fn a_text_of_exactly_the_bound_is_read_and_one_byte_more_is_an_error() {
    assert_eq!(read_bounded("abc".as_bytes(), 3).unwrap(), "abc");
    assert_eq!(read_bounded("".as_bytes(), 0).unwrap(), "");
    assert_eq!(read_bounded("abcd".as_bytes(), 3), Err(HostError));
    assert_eq!(read_bounded("a".as_bytes(), 0), Err(HostError));
    assert_eq!(read_bounded("abc".as_bytes(), u64::MAX).unwrap(), "abc");
}

#[test]
fn a_text_that_is_not_text_is_an_error() {
    assert_eq!(read_bounded(&[0xff, 0xfe][..], 10), Err(HostError));
}

#[test]
fn a_list_of_exactly_the_bound_is_kept_and_one_more_is_an_error() {
    let items = |n: u32| (0..n).map(Ok);
    assert_eq!(collect_bounded(items(3), 3).unwrap(), [0, 1, 2]);
    assert_eq!(collect_bounded(items(0), 0).unwrap(), Vec::<u32>::new());
    assert_eq!(collect_bounded(items(4), 3), Err(HostError));
    assert_eq!(collect_bounded(items(1), 0), Err(HostError));
}

#[test]
fn only_one_more_than_the_bound_is_asked_for() {
    let mut asked = 0;
    let counting = (0..1000).map(|n| {
        asked += 1;
        Ok(n)
    });
    assert!(collect_bounded(counting, 5).is_err());
    assert_eq!(asked, 6);
}

#[test]
fn an_item_that_is_an_error_makes_the_list_one() {
    let items = vec![Ok(1), Err(HostError), Ok(3)];
    assert_eq!(collect_bounded(items.into_iter(), 10), Err(HostError));
}
