use super::*;

#[test]
fn a_name_or_an_address_is_told_apart() {
    assert_eq!(parse("kernel.org"), Ok(Query::Name("kernel.org".into())));
    assert_eq!(
        parse("  example.com. "),
        Ok(Query::Name("example.com".into()))
    );
    assert_eq!(
        parse("_sip._tcp.example.com"),
        Ok(Query::Name("_sip._tcp.example.com".into()))
    );
    assert_eq!(parse("localhost"), Ok(Query::Name("localhost".into())));
    assert_eq!(
        parse("1.1.1.1"),
        Ok(Query::Address("1.1.1.1".parse().unwrap()))
    );
    assert_eq!(
        parse("2606:4700::1111"),
        Ok(Query::Address("2606:4700::1111".parse().unwrap()))
    );
}

#[test]
fn what_could_not_be_asked_is_refused() {
    assert_eq!(parse(""), Err(QueryError::Empty));
    assert_eq!(parse("   "), Err(QueryError::Empty));
    let long_label = "a".repeat(64);
    let long_name = format!(
        "{}.{}.{}.{}.com",
        "a".repeat(62),
        "b".repeat(62),
        "c".repeat(62),
        "d".repeat(62)
    );
    for bad in [
        "a..b",
        ".a",
        "-.",
        "a b",
        "a/b",
        "caf\u{e9}.org",
        "a\nb",
        "a;rm",
        &long_label,
        &long_name,
    ] {
        assert_eq!(parse(bad), Err(QueryError::Name), "{bad:?}");
    }
}
