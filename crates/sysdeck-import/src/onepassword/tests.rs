//! What the export of 1Password gives: logins, notes, codes, vaults, and what is left out.

use std::io::Write;

use sysdeck_vault::{Entry, Kind};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{Error, Format, LeftOut, detect, read};

/// A zip with these members, in this order, compressed.
pub(super) fn zip_of(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in members {
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

pub(super) fn pux(json: &str) -> Vec<u8> {
    zip_of(&[("export.data", json.as_bytes())])
}

const EXPORT: &str = r#"{"accounts": [
 {"attrs": {"name": "Ana"}, "vaults": [
  {"attrs": {"name": "Personal"}, "items": [
   {"categoryUuid": "001", "state": "active", "trashed": false,
    "overview": {"title": "Mail", "url": "https://mail.example",
                 "urls": [{"url": "https://other.example"}]},
    "details": {"notesPlain": "my mail",
     "loginFields": [
       {"designation": "username", "value": "ana", "name": "username"},
       {"designation": "password", "value": "hunter2", "name": "password"},
       {"designation": "", "value": true, "name": "remember"}],
     "sections": [
       {"title": "", "fields": [{"title": "x", "value": {"string": "no"}}]},
       {"title": "Security", "fields": [
         {"title": "code", "value": {"totp": "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP"}}]}]}},
   {"categoryUuid": "003", "overview": {"title": "Wifi code"},
    "details": {"notesPlain": "the code is 42", "loginFields": [], "sections": []}},
   {"categoryUuid": "002", "overview": {"title": "Visa"}, "details": {}},
   {"categoryUuid": "001", "trashed": true, "overview": {"title": "Old"}, "details": {}},
   {"categoryUuid": "001", "state": "archived", "overview": {"title": "Older"}, "details": {}}
  ]},
  {"attrs": {"name": "Work"}, "items": [
   {"categoryUuid": "001", "overview": {"title": "VPN", "urls": [{"url": "https://vpn.example"}]},
    "details": {"loginFields": [
       {"designation": "username", "value": "ana.w"},
       {"designation": "password", "value": "s3cret"}]}}
  ]}]},
 {"attrs": {"name": "Bob"}, "vaults": [
  {"attrs": {"name": "Shared"}, "items": [
   {"categoryUuid": "001", "overview": {"title": "Forum"},
    "details": {"loginFields": [{"designation": "password", "value": "pw"}]}}
  ]}]}
]}"#;

fn get<'a>(entries: &'a [Entry], name: &str) -> &'a Entry {
    entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no {name}: {entries:?}"))
}

#[test]
fn a_pux_gives_logins_notes_and_codes_and_counts_what_is_left_out() {
    let imported = read(&pux(EXPORT), None).unwrap();
    assert_eq!(imported.format, Format::OnePasswordPux);
    assert_eq!(
        imported.left_out,
        LeftOut {
            other_types: 3,
            unusable: 0
        }
    );
    let names: Vec<_> = imported.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        ["Mail", "Mail (code)", "Wifi code", "VPN", "Forum"],
        "in the order of the file"
    );
    let mail = get(&imported.entries, "Mail");
    assert_eq!(mail.kind, Kind::Password);
    assert_eq!(mail.secret.as_str(), "hunter2");
    assert_eq!(mail.notes.as_str(), "my mail");
    assert_eq!(mail.attributes["user"], "ana");
    assert_eq!(mail.attributes["url"], "https://mail.example");
    assert_eq!(mail.attributes["folder"], "Personal");
    let code = get(&imported.entries, "Mail (code)");
    assert_eq!(code.kind, Kind::Totp);
    assert_eq!(
        code.secret.as_str(),
        "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP"
    );
    assert_eq!(code.attributes["folder"], "Personal");
}

#[test]
fn a_secure_note_is_a_secret_and_the_other_vaults_and_accounts_are_read() {
    let imported = read(&pux(EXPORT), None).unwrap();
    let note = get(&imported.entries, "Wifi code");
    assert_eq!(note.kind, Kind::Secret);
    assert_eq!(note.secret.as_str(), "the code is 42");
    assert!(note.notes.is_empty());
    let vpn = get(&imported.entries, "VPN");
    assert_eq!(
        vpn.attributes["url"], "https://vpn.example",
        "from the list"
    );
    assert_eq!(vpn.attributes["folder"], "Work");
    let forum = get(&imported.entries, "Forum");
    assert_eq!(forum.attributes["folder"], "Shared");
    assert!(!forum.attributes.contains_key("user"));
}

#[test]
fn the_pux_is_told_by_its_zip_and_its_member() {
    assert_eq!(detect(&pux("{}")), Some(Format::OnePasswordPux));
    assert_eq!(detect(&zip_of(&[("other", b"{}")])), None);
    assert_eq!(detect(b"PK\x03\x04"), None);
    assert_eq!(
        detect(b"{}"),
        Some(Format::BitwardenJson),
        "a JSON is not a zip"
    );
}

#[test]
fn an_export_without_items_is_an_empty_one_and_the_fields_it_lacks_are_fine() {
    for json in [r#"{}"#, r#"{"accounts": []}"#, r#"{"accounts": [{}]}"#] {
        let imported = read(&pux(json), Some(Format::OnePasswordPux)).unwrap();
        assert!(imported.entries.is_empty());
        assert_eq!(imported.left_out, LeftOut::default());
    }
}

#[test]
fn an_item_with_no_title_is_named_by_its_address() {
    let json = r#"{"accounts":[{"vaults":[{"items":[
        {"categoryUuid":"001","overview":{"url":"https://x.example"},"details":{}}]}]}]}"#;
    let imported = read(&pux(json), None).unwrap();
    assert_eq!(imported.entries[0].name, "https://x.example");
}

#[test]
fn an_empty_username_field_does_not_hide_a_later_one() {
    let json = r#"{"accounts":[{"vaults":[{"items":[{"categoryUuid":"001",
        "overview":{"title":"A"},"details":{"loginFields":[
        {"designation":"username","value":""},
        {"designation":"username","value":"second"},
        {"designation":"password","value":"p"}]}}]}]}]}"#;
    let imported = read(&pux(json), None).unwrap();
    assert_eq!(imported.entries[0].attributes["user"], "second");
}

#[test]
fn text_that_is_not_json_is_an_error_with_the_place() {
    let error = read(&pux("not json"), Some(Format::OnePasswordPux)).unwrap_err();
    assert!(
        matches!(&error, Error::Malformed(place) if place.starts_with("line 1, column")),
        "{error:?}"
    );
    let wrong_shape = read(&pux(r#"{"accounts": 7}"#), Some(Format::OnePasswordPux));
    assert!(matches!(wrong_shape, Err(Error::Malformed(_))));
}

#[test]
fn more_entries_than_a_vault_holds_are_refused_with_the_number() {
    let item = r#"{"categoryUuid":"001","overview":{"title":"n"},"details":{}}"#;
    let items = vec![item; 4097].join(",");
    let json = format!(r#"{{"accounts":[{{"vaults":[{{"items":[{items}]}}]}}]}}"#);
    assert_eq!(read(&pux(&json), None).unwrap_err(), Error::TooMany(4097));
}
