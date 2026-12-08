use super::*;

#[test]
fn a_port_or_a_range_of_one_protocol_is_read_and_written_back() {
    for text in ["22/tcp", "6000-6010/udp", "1/sctp", "65535/dccp"] {
        assert_eq!(Port::parse(text).unwrap().to_string(), text);
    }
    let range = Port::parse(" 80-90/tcp ").unwrap();
    assert_eq!((range.range().as_str(), range.protocol()), ("80-90", "tcp"));
}

#[test]
fn what_is_not_a_port_is_refused() {
    for text in [
        "",
        "80",
        "0/tcp",
        "65536/tcp",
        "90-80/tcp",
        "80/icmp",
        "+80/tcp",
        "80-/tcp",
        "a/tcp",
        "80/tcp/x",
    ] {
        assert_eq!(Port::parse(text), None, "{text:?}");
    }
}

#[test]
fn only_plain_names_are_kept_sorted_and_bounded() {
    let names = ["b", "a", "", "x y", "x\u{1b}", &"n".repeat(65)].map(String::from);
    assert_eq!(plain_names(names, 8), ["a", "b"]);
    assert_eq!(plain_names(["a", "b", "c"].map(String::from), 2).len(), 2);
}

#[test]
fn what_lets_ssh_in_is_told_apart() {
    assert!(Entry::Service("ssh".into()).is_ssh());
    assert!(!Entry::Service("http".into()).is_ssh());
    assert!(Entry::Port(Port::parse("20-30/tcp").unwrap()).is_ssh());
    assert!(!Entry::Port(Port::parse("22/udp").unwrap()).is_ssh());
    assert!(!Entry::Port(Port::parse("23/tcp").unwrap()).is_ssh());
}
