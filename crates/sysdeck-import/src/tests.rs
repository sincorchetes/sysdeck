use sysdeck_vault::{Entry, Kind};

use super::*;

const BITWARDEN_JSON: &str = r#"{
  "encrypted": false,
  "folders": [{"id": "f1", "name": "Work"}],
  "items": [
    {"type": 1, "name": "Mail", "notes": "my mail", "folderId": "f1",
     "fields": [{"name": "pin", "value": "1234", "type": 1}],
     "login": {"username": "ana", "password": "hunter2",
               "totp": "JBSWY3DPEHPK3PXP",
               "uris": [{"uri": "https://mail.example"}, {"uri": "https://other.example"}]}},
    {"type": 2, "name": "Wifi code", "notes": "the code is 42", "folderId": null},
    {"type": 3, "name": "Visa", "card": {"number": "4111"}},
    {"type": 4, "name": "Me", "identity": {}}
  ]
}"#;

fn read_json(text: &str) -> Result<Imported, Error> {
    read(text.as_bytes(), None)
}

fn get<'a>(imported: &'a Imported, name: &str) -> &'a Entry {
    imported
        .entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no {name}: {:?}", imported.entries))
}

#[test]
fn a_bitwarden_json_gives_logins_notes_and_codes_and_counts_the_rest() {
    let imported = read_json(BITWARDEN_JSON).unwrap();
    assert_eq!(imported.format, Format::BitwardenJson);
    assert_eq!(
        imported.left_out,
        LeftOut {
            other_types: 2,
            unusable: 0
        }
    );
    assert_eq!(imported.entries.len(), 3);
    let mail = get(&imported, "Mail");
    assert_eq!(mail.kind, Kind::Password);
    assert_eq!(mail.secret.as_str(), "hunter2");
    assert_eq!(mail.attributes["username"], "ana");
    assert_eq!(mail.attributes["url"], "https://mail.example");
    assert_eq!(mail.attributes["folder"], "Work");
    assert_eq!(mail.notes.as_str(), "my mail\npin: 1234");
    let code = get(&imported, "Mail (code)");
    assert_eq!(code.kind, Kind::Totp);
    assert_eq!(code.secret.as_str(), "JBSWY3DPEHPK3PXP");
    let note = get(&imported, "Wifi code");
    assert_eq!(note.kind, Kind::Secret);
    assert_eq!(note.secret.as_str(), "the code is 42");
    assert!(!note.attributes.contains_key("folder"));
}

#[test]
fn what_is_read_has_no_id_and_would_be_taken_by_the_vault() {
    let imported = read_json(BITWARDEN_JSON).unwrap();
    for entry in imported.entries {
        assert!(entry.id.is_empty());
        let mut probe = entry;
        probe.id = "a".repeat(32);
        assert!(probe.check().is_ok());
    }
}

#[test]
fn an_encrypted_export_and_a_broken_one_are_told_apart() {
    assert_eq!(
        read_json(r#"{"encrypted": true, "items": []}"#).unwrap_err(),
        Error::Encrypted
    );
    let broken = read_json("{\"items\": [\n  {\"type\": 1,,}]}").unwrap_err();
    assert_eq!(broken, Error::Malformed("line 2, column 14".into()));
    assert!(matches!(
        read_json(r#"{"nothing": 1}"#),
        Err(Error::Malformed(_))
    ));
}

#[test]
fn an_item_that_does_not_fit_the_vault_is_counted_and_not_kept() {
    let long = "x".repeat(70_000);
    let text = format!(
        r#"{{"items": [
            {{"type": 1, "name": "big", "login": {{"password": "{long}"}}}},
            {{"type": 1, "name": "bad code", "login": {{"password": "p", "totp": "not a code!"}}}},
            {{"type": 1, "name": "fine", "login": {{"password": "p"}}}}
        ]}}"#
    );
    let imported = read_json(&text).unwrap();
    assert_eq!(imported.left_out.unusable, 2);
    let names: Vec<&str> = imported.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        ["bad code", "fine"],
        "the login stays when only its code fails"
    );
}

#[test]
fn an_item_with_no_name_is_named_by_what_it_says() {
    let text = r#"{"items": [
        {"type": 1, "name": "", "login": {"password": "p", "uris": [{"uri": "https://a.example"}]}},
        {"type": 1, "name": "", "login": {"username": "bob", "password": "p"}},
        {"type": 1, "name": "", "login": {"password": "p"}}
    ]}"#;
    let imported = read_json(text).unwrap();
    let names: Vec<&str> = imported.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["https://a.example", "bob", "(no name)"]);
}

#[test]
fn control_characters_do_not_get_into_names_and_attributes() {
    let text = "{\"items\": [{\"type\": 1, \"name\": \"a\\u0007b\", \"login\": {\"username\": \"x\\ty\", \"password\": \"p\"}}]}";
    let imported = read_json(text).unwrap();
    assert_eq!(imported.entries[0].name, "a b");
    assert_eq!(imported.entries[0].attributes["username"], "x y");
}

const BITWARDEN_CSV: &str = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
Work,1,login,Mail,\"my\nmail\",pin: 1234,0,\"https://mail.example\nhttps://other.example\",ana,hunter2,JBSWY3DPEHPK3PXP\n\
,0,note,Wifi code,the code is 42,,0,,,,\n\
,0,card,Visa,,,0,,,,\n";

#[test]
fn a_bitwarden_csv_gives_the_same_as_its_json() {
    let imported = read(BITWARDEN_CSV.as_bytes(), None).unwrap();
    assert_eq!(imported.format, Format::BitwardenCsv);
    assert_eq!(
        imported.left_out,
        LeftOut {
            other_types: 1,
            unusable: 0
        }
    );
    let mail = get(&imported, "Mail");
    assert_eq!(mail.secret.as_str(), "hunter2");
    assert_eq!(mail.attributes["url"], "https://mail.example");
    assert_eq!(mail.attributes["folder"], "Work");
    assert_eq!(mail.notes.as_str(), "my\nmail\npin: 1234");
    assert_eq!(get(&imported, "Mail (code)").kind, Kind::Totp);
    assert_eq!(
        get(&imported, "Wifi code").secret.as_str(),
        "the code is 42"
    );
}

#[test]
fn a_bitwarden_csv_without_what_it_needs_is_an_error() {
    let text = "folder,favorite,login_uri,login_username\nx,0,y,z\n";
    assert!(matches!(
        read(text.as_bytes(), Some(Format::BitwardenCsv)),
        Err(Error::Malformed(_))
    ));
}

const LASTPASS: &str = "url,username,password,totp,extra,name,grouping,fav\n\
https://mail.example,ana,hunter2,JBSWY3DPEHPK3PXP,my notes,Mail,Work,0\n\
http://sn,,,,the code is 42,Wifi code,Home,0\n";

#[test]
fn a_lastpass_csv_gives_logins_and_secure_notes() {
    let imported = read(LASTPASS.as_bytes(), None).unwrap();
    assert_eq!(imported.format, Format::LastPassCsv);
    assert_eq!(imported.left_out, LeftOut::default());
    let mail = get(&imported, "Mail");
    assert_eq!(mail.secret.as_str(), "hunter2");
    assert_eq!(mail.attributes["url"], "https://mail.example");
    assert_eq!(mail.attributes["folder"], "Work");
    assert_eq!(mail.notes.as_str(), "my notes");
    assert_eq!(get(&imported, "Mail (code)").kind, Kind::Totp);
    let note = get(&imported, "Wifi code");
    assert_eq!(note.kind, Kind::Secret);
    assert_eq!(note.secret.as_str(), "the code is 42");
    assert!(!note.attributes.contains_key("url"));
}

#[test]
fn an_older_lastpass_csv_has_no_code_column() {
    let text = "url,username,password,extra,name,grouping,fav\nhttps://a.example,u,p,,A,,0\n";
    let imported = read(text.as_bytes(), None).unwrap();
    assert_eq!(imported.entries.len(), 1);
    assert_eq!(imported.entries[0].secret.as_str(), "p");
}

#[test]
fn the_format_is_told_by_the_beginning_of_the_file() {
    assert_eq!(detect(b"{\"items\": []}"), Some(Format::BitwardenJson));
    assert_eq!(
        detect(b"\xEF\xBB\xBF  {\"items\": []}"),
        Some(Format::BitwardenJson)
    );
    assert_eq!(detect(BITWARDEN_CSV.as_bytes()), Some(Format::BitwardenCsv));
    assert_eq!(detect(LASTPASS.as_bytes()), Some(Format::LastPassCsv));
    assert_eq!(detect(b"name,password\nx,y\n"), None);
    assert_eq!(detect(b""), None);
    assert_eq!(detect(b"\xff\xfe\x00"), None);
    assert_eq!(read(b"hello", None).unwrap_err(), Error::NotRecognised);
}

#[test]
fn a_byte_order_mark_does_not_stop_a_csv() {
    let text = format!("\u{feff}{LASTPASS}");
    assert_eq!(read(text.as_bytes(), None).unwrap().entries.len(), 3);
}

#[test]
fn a_file_that_is_not_text_is_an_error_with_the_place() {
    let mut bytes = b"url,username,password,extra,name,grouping,fav\n".to_vec();
    bytes.extend([0xff, 0xfe]);
    assert_eq!(
        read(&bytes, Some(Format::LastPassCsv)).unwrap_err(),
        Error::Malformed("not text (byte 46)".into())
    );
}

#[test]
fn the_file_and_the_number_of_entries_are_bounded() {
    let big = vec![b' '; MAX_FILE + 1];
    assert_eq!(
        read(&big, Some(Format::BitwardenJson)).unwrap_err(),
        Error::TooBig(MAX_FILE + 1)
    );
    let items: Vec<String> = (0..4097)
        .map(|n| format!(r#"{{"type": 1, "name": "n{n}", "login": {{"password": "p"}}}}"#))
        .collect();
    let text = format!(r#"{{"items": [{}]}}"#, items.join(","));
    assert_eq!(read_json(&text).unwrap_err(), Error::TooMany(4097));
    let fits: Vec<String> = items[..4096].to_vec();
    let text = format!(r#"{{"items": [{}]}}"#, fits.join(","));
    assert_eq!(read_json(&text).unwrap().entries.len(), 4096);
}

#[test]
fn a_login_and_its_code_that_together_pass_the_limit_are_refused_with_the_number() {
    let items: Vec<String> = (0..2049)
        .map(|n| {
            format!(r#"{{"type": 1, "name": "n{n}", "login": {{"password": "p", "totp": "JBSWY3DPEHPK3PXP"}}}}"#)
        })
        .collect();
    let text = format!(r#"{{"items": [{}]}}"#, items.join(","));
    assert_eq!(read_json(&text).unwrap_err(), Error::TooMany(4098));
}

#[test]
fn the_errors_say_what_they_are() {
    assert_eq!(
        Error::TooBig(5).to_string(),
        "the file is too big (5 bytes)"
    );
    assert_eq!(
        Error::NotRecognised.to_string(),
        "it is not a file of a format that is read"
    );
    assert_eq!(
        Error::Encrypted.to_string(),
        "the export is protected with a password"
    );
    assert_eq!(
        Error::Malformed("x".into()).to_string(),
        "the file is not whole: x"
    );
    assert_eq!(
        Error::TooMany(5000).to_string(),
        "it has 5000 entries and a vault holds 4096 at most"
    );
    assert_eq!(Format::BitwardenJson.name(), "Bitwarden (JSON)");
    assert_eq!(Format::BitwardenCsv.name(), "Bitwarden (CSV)");
    assert_eq!(Format::LastPassCsv.name(), "LastPass (CSV)");
}
