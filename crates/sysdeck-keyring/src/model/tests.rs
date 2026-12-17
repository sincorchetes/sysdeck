use super::*;

fn row(id: &str, name: &str) -> Row {
    (id.into(), "password".into(), name.into(), HashMap::new())
}

#[test]
fn the_vault_is_missing_locked_or_open() {
    assert_eq!(Vault::of(false, false), Vault::Missing);
    assert_eq!(Vault::of(false, true), Vault::Missing);
    assert_eq!(Vault::of(true, false), Vault::Locked);
    assert_eq!(Vault::of(true, true), Vault::Unlocked);
}

#[test]
fn text_from_the_bus_loses_its_control_characters_and_is_cut() {
    assert_eq!(clean("a\u{1b}[31mb\n", 10), "a[31mb");
    assert_eq!(clean("abcdef", 3), "abc");
}

#[test]
fn what_is_listed_is_cleaned_and_bounded() {
    let mut attributes = HashMap::new();
    attributes.insert("user".to_owned(), "an\u{7}a".to_owned());
    for at in 0..100 {
        attributes.insert(format!("a{at:03}"), "x".into());
    }
    let rows = vec![("id".into(), "totp".into(), "bank\u{1b}".into(), attributes)];
    let snapshot = Snapshot::from_rows(rows, HashMap::new(), false);
    let item = &snapshot.items[0];
    assert_eq!(item.name, "bank");

    assert_eq!(item.attributes.len(), MAX_ATTRIBUTES);
    assert_eq!(snapshot.vault, Vault::Unlocked);
}

#[test]
fn no_more_entries_than_the_vault_holds_are_kept() {
    let rows = (0..MAX_ITEMS + 10)
        .map(|at| row(&format!("{at}"), "n"))
        .collect();
    assert_eq!(
        Snapshot::from_rows(rows, HashMap::new(), false).items.len(),
        MAX_ITEMS
    );
}

#[test]
fn a_locked_snapshot_lists_nothing() {
    let snapshot = Snapshot::locked(Vault::Locked, false);
    assert!(snapshot.items.is_empty() && snapshot.codes.is_empty());
    assert_eq!(
        Item {
            id: String::new(),
            kind: String::new(),
            name: String::new(),
            attributes: BTreeMap::new()
        }
        .attribute("user"),
        ""
    );
}

#[test]
fn the_attributes_that_are_kept_are_cleaned() {
    let attributes = HashMap::from([("user".to_owned(), "an\u{7}a".to_owned())]);
    let rows = vec![("id".into(), "password".into(), "bank".into(), attributes)];
    let snapshot = Snapshot::from_rows(rows, HashMap::new(), false);
    assert_eq!(snapshot.items[0].attribute("user"), "ana");
}

#[test]
fn whether_the_login_opens_it_is_kept_locked_or_not() {
    assert!(Snapshot::locked(Vault::Locked, true).login_slot);
    assert!(!Snapshot::locked(Vault::Locked, false).login_slot);
    assert!(Snapshot::from_rows(vec![], HashMap::new(), true).login_slot);
}
