use sysdeck_vault::Kind;

use crate::{Error, Format, Imported, LeftOut, detect, read};

/// What `keepassxc-cli export -f csv` writes (the dates and icons are as it wrote them).
const KEEPASSXC: &str = "\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\",\"Icon\",\"Last Modified\",\"Created\"\n\
\"Passwords\",\"Plain\",\"bob\",\"rootpw\",\"\",\"\",\"\",\"0\",\"2026-12-17T16:05:10Z\",\"2026-12-17T16:05:10Z\"\n\
\"Passwords/Email\",\"Gmail\",\"alice\",\"s3cret-gmail\",\"https://mail.example\",\"line one\",\"otpauth://totp/Gmail?secret=JBSWY3DPEHPK3PXP\",\"0\",\"\",\"\"\n\
\"Passwords/Email/Deep\",\"Quoted \"\"x\"\"\",\"\",\"p,w\",\"\",\"two\nlines\",\"\",\"0\",\"\",\"\"\n";

/// The default of KeePass 2: no `TOTP`, and the group is as the file says.
const KEEPASS2: &str = "\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\"\n\
\"General\",\"Bank\",\"carol\",\"pin\",\"https://bank.example\",\"\"\n";

fn import(text: &str) -> Imported {
    read(text.as_bytes(), None).unwrap()
}

fn get<'a>(imported: &'a Imported, name: &str) -> &'a sysdeck_vault::Entry {
    imported
        .entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no {name}: {:?}", imported.entries))
}

#[test]
fn the_export_of_keepassxc_is_found_and_read_with_its_groups_and_code() {
    assert_eq!(detect(KEEPASSXC.as_bytes()), Some(Format::KeePassCsv));
    let imported = import(KEEPASSXC);
    assert_eq!(imported.format, Format::KeePassCsv);
    assert_eq!(imported.left_out, LeftOut::default());
    assert_eq!(imported.entries.len(), 4);
    let plain = get(&imported, "Plain");
    assert_eq!(plain.kind, Kind::Password);
    assert_eq!(plain.secret.as_str(), "rootpw");
    assert_eq!(plain.attributes["user"], "bob");
    assert!(
        !plain.attributes.contains_key("folder"),
        "the root is no folder"
    );
    let gmail = get(&imported, "Gmail");
    assert_eq!(gmail.attributes["folder"], "Email");
    assert_eq!(gmail.attributes["url"], "https://mail.example");
    assert_eq!(gmail.notes.as_str(), "line one");
    let code = get(&imported, "Gmail (code)");
    assert_eq!(code.kind, Kind::Totp);
    assert!(code.secret.starts_with("otpauth://totp/"));
    assert_eq!(code.attributes["folder"], "Email");
}

#[test]
fn quotes_commas_and_line_breaks_inside_a_field_are_kept() {
    let imported = import(KEEPASSXC);
    let deep = get(&imported, "Quoted \"x\"");
    assert_eq!(deep.secret.as_str(), "p,w");
    assert_eq!(deep.notes.as_str(), "two\nlines");
    assert_eq!(deep.attributes["folder"], "Email/Deep");
}

#[test]
fn the_export_of_keepass_2_keeps_the_group_as_it_is() {
    assert_eq!(detect(KEEPASS2.as_bytes()), Some(Format::KeePassCsv));
    let imported = import(KEEPASS2);
    let bank = get(&imported, "Bank");
    assert_eq!(bank.attributes["folder"], "General");
    assert_eq!(bank.secret.as_str(), "pin");
    assert_eq!(imported.entries.len(), 1);
}

#[test]
fn the_header_is_found_with_any_case_spaces_and_no_quotes() {
    for header in [
        "group,title,username,password",
        "\"Group\", \"Title\" , \"Username\",\"Password\",\"Notes\"",
        "Password,Username,Title,Group",
    ] {
        assert_eq!(
            detect(format!("{header}\n").as_bytes()),
            Some(Format::KeePassCsv),
            "{header}"
        );
    }
}

#[test]
fn what_is_not_this_header_is_not_taken_for_it() {
    for header in [
        "group,title,username",
        "title,username,password",
        "grouping,title,username,password,x",
        "url,username,password,totp,extra,name,grouping,fav",
        "name,login_uri,login_username,login_password",
    ] {
        assert_ne!(
            detect(format!("{header}\n").as_bytes()),
            Some(Format::KeePassCsv),
            "{header}"
        );
    }
}

#[test]
fn a_header_with_no_title_or_no_password_is_an_error_with_its_reason() {
    for header in [
        "group,username,password,title",
        "group,title,username,password",
    ] {
        let broken = header.replace("title", "x").replace("password", "y");
        let result = read(
            format!("{broken}\na,b,c,d\n").as_bytes(),
            Some(Format::KeePassCsv),
        );
        assert!(
            matches!(result, Err(Error::Malformed(_))),
            "{broken}: {result:?}"
        );
    }
    let only_password = "group,x,username,password\na,b,c,d\n";
    assert!(read(only_password.as_bytes(), Some(Format::KeePassCsv)).is_err());
    let only_title = "group,title,username,x\na,b,c,d\n";
    assert!(read(only_title.as_bytes(), Some(Format::KeePassCsv)).is_err());
}

#[test]
fn a_file_with_only_the_header_is_empty_and_an_empty_file_is_not_recognised() {
    let imported = import("Group,Title,Username,Password\n");
    assert!(imported.entries.is_empty());
    let empty = read(b"", Some(Format::KeePassCsv));
    assert_eq!(empty.unwrap_err(), Error::NotRecognised);
}

#[test]
fn a_row_that_does_not_fit_the_vault_is_counted_and_not_dropped_silently() {
    let long = "x".repeat(70_000);
    let text = format!("Group,Title,Username,Password\nG,Big,u,{long}\nG,Fine,u,ok\n");
    let imported = import(&text);
    assert_eq!(imported.entries.len(), 1);
    assert_eq!(imported.left_out.unusable, 1);
}

#[test]
fn a_short_row_has_empty_fields_and_a_row_with_only_a_title_is_still_an_entry() {
    let imported = import("Group,Title,Username,Password,URL\nG,Only title\n");
    let entry = get(&imported, "Only title");
    assert_eq!(entry.secret.as_str(), "");
    assert!(!entry.attributes.contains_key("user"));
}

#[test]
fn an_empty_name_is_the_address_or_the_user() {
    let imported =
        import("Group,Title,Username,Password,URL\nG,,bob,p,https://x.example\nG,,bob,q,\n");
    let names: Vec<&str> = imported.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["https://x.example", "bob"]);
}

#[test]
fn a_group_without_a_slash_under_keepassxc_is_no_folder_and_a_slash_is_cut_once() {
    let imported = import("Group,Title,Username,Password,TOTP\nA,one,,p,\nA/B/C,two,,p,\n");
    assert!(!get(&imported, "one").attributes.contains_key("folder"));
    assert_eq!(get(&imported, "two").attributes["folder"], "B/C");
}

#[test]
fn a_totp_column_that_is_a_bare_secret_is_a_code_too() {
    let imported = import("Group,Title,Username,Password,TOTP\nA,one,,p,JBSWY3DPEHPK3PXP\n");
    let code = get(&imported, "one (code)");
    assert_eq!(code.secret.as_str(), "JBSWY3DPEHPK3PXP");
}

#[test]
fn a_code_that_cannot_be_made_is_counted_and_the_login_stays() {
    let imported = import("Group,Title,Username,Password,TOTP\nA,one,,p,not a secret!\n");
    assert_eq!(imported.entries.len(), 1);
    assert_eq!(imported.left_out.unusable, 1);
}
