use super::*;

#[test]
fn an_address_is_four_or_sixteen_bytes_and_nothing_else() {
    assert_eq!(address(&[1, 1, 1, 1]), Some("1.1.1.1".parse().unwrap()));
    assert_eq!(address(&[0; 16]), Some("::".parse().unwrap()));
    for bad in [vec![], vec![1], vec![1, 2, 3], vec![0; 5], vec![0; 17]] {
        assert_eq!(address(&bad), None, "{bad:?}");
    }
}

#[test]
fn interface_zero_or_a_negative_one_is_the_whole_machine() {
    assert_eq!(Link::of(0), Link::Global);
    assert_eq!(Link::of(-4), Link::Global);
    assert_eq!(Link::of(3), Link::Index(3));
    assert!(Link::Global < Link::Index(1));
}

#[test]
fn an_interface_is_called_by_its_name_or_its_number() {
    let s = Snapshot {
        names: vec![(3, "wlan0".into())],
        ..Snapshot::default()
    };
    assert_eq!(s.link_name(Link::Global), "global");
    assert_eq!(s.link_name(Link::Index(3)), "wlan0");
    assert_eq!(s.link_name(Link::Index(9)), "link 9");
}

#[test]
fn the_flags_of_an_answer_say_where_it_came_from() {
    let from = Source::of((1 << 20) | (1 << 9) | (1 << 18));
    assert!(from.cache && from.authenticated && from.encrypted && !from.network);
    assert_eq!(from.protocol, Protocol::Dns);
    assert!(Source::of(1 << 23).network);
    assert!(Source::of(1 << 19).local && Source::of(1 << 21).local && Source::of(1 << 22).local);
    assert_eq!(Source::of(1 << 2).protocol, Protocol::Llmnr);
    assert_eq!(Source::of(1 << 4).protocol, Protocol::Mdns);
    assert_eq!(Source::of(0), Source::default());
}

#[test]
fn a_text_from_the_bus_is_cleaned_and_bounded() {
    assert_eq!(clean("a\u{1b}[2Jb"), "a?[2Jb");
    assert_eq!(clean(&"x".repeat(1000)).len(), MAX_TEXT);
}
