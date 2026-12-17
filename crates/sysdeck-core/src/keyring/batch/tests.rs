use super::*;

fn item(name: &str) -> Item {
    Item {
        kind: "password".into(),
        name: name.into(),
        attributes: BTreeMap::from([("username".to_owned(), "ana".to_owned())]),
        secret: Zeroizing::new("hunter2".into()),
        notes: Zeroizing::new("n".into()),
        replaces: None,
    }
}

#[test]
fn a_batch_goes_in_and_comes_out_the_same() {
    let mut replacing = item("b");
    replacing.replaces = Some("f".repeat(32));
    let bytes = encode(&[item("a"), replacing]).unwrap();
    let items = decode(&bytes).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].name, "a");
    assert_eq!(items[0].secret.as_str(), "hunter2");
    assert_eq!(items[0].attributes["username"], "ana");
    assert_eq!(items[0].replaces, None);
    assert_eq!(items[1].replaces, Some("f".repeat(32)));
}

#[test]
fn the_notes_attributes_and_replaces_may_be_left_out() {
    let items = decode(br#"[{"kind":"secret","name":"n","secret":"s"}]"#).unwrap();
    assert!(items[0].notes.is_empty() && items[0].attributes.is_empty());
    assert_eq!(items[0].replaces, None);
}

#[test]
fn what_is_not_a_batch_is_refused() {
    for bad in [&b""[..], b"{}", b"[1]", b"[{\"kind\":\"x\"}]", b"not json"] {
        assert_eq!(decode(bad).unwrap_err(), Refused::Malformed);
    }
}

#[test]
fn the_items_and_the_bytes_are_bounded() {
    let many: Vec<Item> = (0..MAX_ITEMS).map(|n| item(&n.to_string())).collect();
    assert_eq!(decode(&encode(&many).unwrap()).unwrap().len(), MAX_ITEMS);
    let too_many: Vec<Item> = (0..=MAX_ITEMS).map(|n| item(&n.to_string())).collect();
    assert_eq!(encode(&too_many).unwrap_err(), Refused::TooMany);
    let text = serde_json::to_vec(&too_many).unwrap();
    assert_eq!(decode(&text).unwrap_err(), Refused::TooMany);
    assert_eq!(
        decode(&vec![b' '; MAX_BATCH + 1]).unwrap_err(),
        Refused::TooMany
    );
    let mut big = item("big");
    big.notes = Zeroizing::new("n".repeat(MAX_BATCH));
    assert_eq!(encode(&[big]).unwrap_err(), Refused::TooMany);
}

#[test]
fn what_is_shown_of_an_item_is_never_what_it_holds() {
    let shown = format!("{:?}", item("a"));
    assert!(shown.contains("password") && shown.contains('a'));
    assert!(!shown.contains("hunter2"), "{shown}");
}

#[test]
fn the_bounds_are_what_the_design_says() {
    assert_eq!(MAX_ITEMS, 4096);
    assert_eq!(MAX_BATCH, 20_971_520);
}

#[test]
fn a_batch_of_exactly_the_most_is_taken_and_one_byte_more_is_not() {
    let mut padded = b"[]".to_vec();
    padded.resize(MAX_BATCH, b' ');
    assert!(decode(&padded).unwrap().is_empty());
    padded.push(b' ');
    assert_eq!(decode(&padded).unwrap_err(), Refused::TooMany);

    let base = encode(&[item("big")]).unwrap().len();
    let mut exact = item("big");
    exact.notes = Zeroizing::new("n".repeat(MAX_BATCH - base + 1));
    assert_eq!(encode(&[exact.clone()]).unwrap().len(), MAX_BATCH);
    exact.notes = Zeroizing::new("n".repeat(MAX_BATCH - base + 2));
    assert_eq!(encode(&[exact]).unwrap_err(), Refused::TooMany);
}
