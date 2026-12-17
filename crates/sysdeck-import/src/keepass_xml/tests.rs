use sysdeck_vault::{Entry, Kind};

use crate::{Error, Format, Imported, LeftOut, detect, read};

fn string(key: &str, value: &str) -> String {
    format!("<String><Key>{key}</Key><Value>{value}</Value></String>")
}

fn entry(title: &str, user: &str, password: &str, extra: &str) -> String {
    format!(
        "<Entry><UUID>x</UUID>{}{}{}{extra}</Entry>",
        string("Title", title),
        string("UserName", user),
        string("Password", password)
    )
}

fn file(root: &str, meta: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<KeePassFile><Meta>{meta}</Meta><Root>{root}</Root></KeePassFile>"
    )
}

fn group(name: &str, uuid: &str, inside: &str) -> String {
    format!("<Group><UUID>{uuid}</UUID><Name>{name}</Name>{inside}</Group>")
}

fn import(text: &str) -> Imported {
    read(text.as_bytes(), None).unwrap()
}

fn get<'a>(imported: &'a Imported, name: &str) -> &'a Entry {
    imported
        .entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no {name}: {:?}", imported.entries))
}

#[test]
fn the_export_of_keepassxc_is_found_and_read_with_its_groups() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/xc-export.xml"
    ))
    .unwrap();
    assert_eq!(detect(text.as_bytes()), Some(Format::KeePassXml));
    let imported = import(&text);
    assert_eq!(imported.format, Format::KeePassXml);
    assert_eq!(imported.entries.len(), 2);
    let plain = get(&imported, "Plain");
    assert_eq!(plain.secret.as_str(), "rootpw");
    assert_eq!(plain.attributes["user"], "bob");
    assert!(!plain.attributes.contains_key("folder"));
    let gmail = get(&imported, "Gmail");
    assert_eq!(gmail.secret.as_str(), "s3cret-gmail");
    assert_eq!(gmail.attributes["folder"], "Email");
    assert_eq!(gmail.attributes["url"], "https://mail.example");
    assert_eq!(gmail.notes.as_str(), "line one");
}

#[test]
fn groups_nest_into_a_path_and_the_root_name_is_not_in_it() {
    let inner = group("Deep", "3", &entry("Leaf", "u", "p", ""));
    let outer = group("Mid", "2", &(entry("Middle", "u", "p", "") + &inner));
    let text = file(
        &group("Database", "1", &(entry("Top", "u", "p", "") + &outer)),
        "",
    );
    let imported = import(&text);
    assert!(!get(&imported, "Top").attributes.contains_key("folder"));
    assert_eq!(get(&imported, "Middle").attributes["folder"], "Mid");
    assert_eq!(get(&imported, "Leaf").attributes["folder"], "Mid/Deep");
}

#[test]
fn the_one_time_codes_of_keepassxc_and_of_the_plugin_are_entries_of_their_own() {
    let otp = string("otp", "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP");
    let plugin = string("TimeOtp-Secret-Base32", "JBSWY3DPEHPK3PXQ");
    let seed = string("TOTP Seed", "JBSWY3DPEHPK3PXR");
    let entries =
        entry("A", "u", "p", &otp) + &entry("B", "u", "p", &plugin) + &entry("C", "u", "p", &seed);
    let imported = import(&file(&group("R", "1", &entries), ""));
    assert_eq!(imported.entries.len(), 6);
    assert_eq!(get(&imported, "A (code)").kind, Kind::Totp);
    assert!(get(&imported, "A (code)").secret.starts_with("otpauth://"));
    assert_eq!(
        get(&imported, "B (code)").secret.as_str(),
        "JBSWY3DPEHPK3PXQ"
    );
    assert_eq!(
        get(&imported, "C (code)").secret.as_str(),
        "JBSWY3DPEHPK3PXR"
    );
}

#[test]
fn the_first_field_of_the_code_that_has_something_wins() {
    let fields = string("otp", "  ") + &string("TimeOtp-Secret-Base32", "JBSWY3DPEHPK3PXQ");
    let imported = import(&file(&group("R", "1", &entry("A", "u", "p", &fields)), ""));
    assert_eq!(
        get(&imported, "A (code)").secret.as_str(),
        "JBSWY3DPEHPK3PXQ"
    );
}

#[test]
fn the_bin_of_deleted_entries_is_left_out_and_the_history_is_not_read() {
    let bin = group("Recycle Bin", "BINBIN==", &entry("Deleted", "u", "p", ""));
    let old = "<History>".to_owned() + &entry("Old version", "u", "p", "") + "</History>";
    let kept = entry("Kept", "u", "p", &old);
    let text = file(
        &group("R", "1", &(kept + &bin)),
        "<RecycleBinUUID>BINBIN==</RecycleBinUUID>",
    );
    let imported = import(&text);
    let names: Vec<&str> = imported.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Kept"]);
}

#[test]
fn a_file_with_no_bin_set_reads_every_group() {
    let zero = group(
        "Other",
        "AAAAAAAAAAAAAAAAAAAAAA==",
        &entry("Inside", "u", "p", ""),
    );
    let text = file(
        &group("R", "1", &zero),
        "<RecycleBinUUID>AAAAAAAAAAAAAAAAAAAAAA==</RecycleBinUUID>",
    );
    assert_eq!(import(&text).entries.len(), 1);
    let no_meta = file(
        &group(
            "R",
            "1",
            &group("Other", "", &entry("Inside", "u", "p", "")),
        ),
        "<RecycleBinUUID/>",
    );
    assert_eq!(import(&no_meta).entries.len(), 1);
}

#[test]
fn a_value_that_is_encrypted_is_refused_with_the_way_out() {
    let protected =
        "<String><Key>Password</Key><Value Protected=\"True\">c2VjcmV0</Value></String>";
    let text = file(&group("R", "1", &format!("<Entry>{protected}</Entry>")), "");
    let error = read(text.as_bytes(), None).unwrap_err();
    assert!(
        matches!(&error, Error::Malformed(why) if why.contains("KDBX")),
        "{error:?}"
    );
    let in_memory =
        "<String><Key>Password</Key><Value ProtectInMemory=\"True\">kept</Value></String>";
    let text = file(&group("R", "1", &format!("<Entry>{in_memory}</Entry>")), "");
    assert_eq!(import(&text).entries[0].secret.as_str(), "kept");
}

#[test]
fn entities_cdata_and_missing_fields_are_read_as_text() {
    let fields = string("Title", "A &amp; B &lt;ok&gt;")
        + "<String><Key>Notes</Key><Value><![CDATA[a<b]]></Value></String>";
    let text = file(
        &group(
            "R",
            "1",
            &format!(
                "<Entry>{fields}<String><Key>Password</Key><Value/></String><String/></Entry>"
            ),
        ),
        "",
    );
    let imported = import(&text);
    let entry = get(&imported, "A & B <ok>");
    assert_eq!(entry.notes.as_str(), "a<b");
    assert_eq!(entry.secret.as_str(), "");
}

#[test]
fn a_document_that_is_not_whole_or_that_asks_for_much_is_an_error_and_never_a_panic() {
    let broken = "<KeePassFile><Root><Group><Entry></Group></Root>";
    assert!(matches!(
        read(broken.as_bytes(), Some(Format::KeePassXml)),
        Err(Error::Malformed(_))
    ));
    let dtd = "<?xml version=\"1.0\"?><!DOCTYPE KeePassFile [<!ENTITY a \"aaaa\">]><KeePassFile><Root/></KeePassFile>";
    assert!(matches!(
        read(dtd.as_bytes(), Some(Format::KeePassXml)),
        Err(Error::Malformed(_))
    ));
    let other = "<Something><Root/></Something>";
    assert_eq!(
        read(other.as_bytes(), Some(Format::KeePassXml)).unwrap_err(),
        Error::NotRecognised
    );
}

#[test]
fn groups_nested_too_deep_are_an_error() {
    let nested = |wraps: usize| {
        let mut inside = entry("Deep", "u", "p", "");
        for depth in 0..wraps {
            inside = group(&format!("g{depth}"), "1", &inside);
        }
        file(&inside, "")
    };
    assert_eq!(import(&nested(65)).entries.len(), 1);
    for wraps in [66, 70] {
        let result = read(nested(wraps).as_bytes(), None);
        assert!(
            matches!(result, Err(Error::Malformed(_))),
            "{wraps}: {result:?}"
        );
    }
}

#[test]
fn too_many_nodes_are_an_error() {
    let many = "<a/>".repeat(1_100_000);
    let text = file(&many, "");
    assert!(matches!(
        read(text.as_bytes(), Some(Format::KeePassXml)),
        Err(Error::Malformed(_))
    ));
}

#[test]
fn an_empty_name_and_an_unusable_entry_are_counted_not_dropped() {
    let long = "x".repeat(70_000);
    let text = file(
        &group(
            "R",
            "1",
            &(entry("Big", "u", &long, "") + &entry("Fine", "u", "p", "")),
        ),
        "",
    );
    let imported = import(&text);
    assert_eq!(imported.entries.len(), 1);
    assert_eq!(
        imported.left_out,
        LeftOut {
            other_types: 0,
            unusable: 1
        }
    );
}

#[test]
fn only_a_file_that_says_it_is_keepass_is_found() {
    assert!(detect(b"<?xml version=\"1.0\"?><KeePassFile></KeePassFile>").is_some());
    assert_eq!(detect(b"<?xml version=\"1.0\"?><other/>"), None);
    assert_eq!(detect(b"KeePassFile"), None);
}
