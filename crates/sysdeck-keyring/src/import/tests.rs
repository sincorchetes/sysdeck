use std::{collections::BTreeMap, fs, path::PathBuf};

use super::*;

/// A folder of the test, removed when it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-import-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path.display().to_string()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const LASTPASS: &str = "url,username,password,totp,extra,name,grouping,fav\n\
https://mail.example,ana,hunter2,JBSWY3DPEHPK3PXP,,Mail,Work,0\n\
https://bank.example,ana,Zr7!kP2#mWq9vL4x,,,Bank,,0\n\
http://sn,,,,the code is 42,Wifi code,,0\n";

fn held(id: &str, kind: &str, name: &str, user: &str, url: &str) -> Item {
    Item {
        id: id.into(),
        kind: kind.into(),
        name: name.into(),
        attributes: BTreeMap::from([
            ("user".to_owned(), user.to_owned()),
            ("url".to_owned(), url.to_owned()),
        ]),
    }
}

#[test]
fn a_file_is_read_and_counted() {
    let scratch = Scratch::new("count");
    let path = scratch.file("lastpass.csv", LASTPASS);
    let preview = prep(&path, &[]).unwrap();
    assert_eq!(preview.format, "LastPass (CSV)");
    assert_eq!(preview.candidates.len(), 4);
    assert_eq!(preview.codes, 1);
    assert_eq!(preview.present, 0);
    assert_eq!(preview.weak, 1, "hunter2 is weak, the other is not");
    assert_eq!((preview.other_types, preview.unusable), (0, 0));
}

#[test]
fn what_the_keyring_has_is_found_by_kind_name_user_and_address() {
    let scratch = Scratch::new("present");
    let path = scratch.file("lastpass.csv", LASTPASS);
    let held = [
        held("a", "password", "Mail", "ana", "https://mail.example"),
        held("b", "password", "Bank", "bob", "https://bank.example"),
        held("c", "secret", "Mail (code)", "", ""),
        held("d", "totp", "Mail (code)", "ana", "https://mail.example"),
    ];
    let preview = prep(&path, &held).unwrap();
    assert_eq!(
        preview.present, 2,
        "Mail and its code; Bank has another user"
    );
    let found: Vec<Option<&str>> = preview
        .candidates
        .iter()
        .map(|c| c.existing.as_deref())
        .collect();
    assert_eq!(found, [Some("a"), Some("d"), None, None]);
}

#[test]
fn the_policy_says_what_is_written_of_what_is_there_already() {
    let scratch = Scratch::new("policy");
    let path = scratch.file("lastpass.csv", LASTPASS);
    let held = [held("a", "password", "Mail", "ana", "https://mail.example")];
    let preview = prep(&path, &held).unwrap();
    let names =
        |items: &[batch::Item]| -> Vec<String> { items.iter().map(|i| i.name.clone()).collect() };
    let skip = preview.plan(Policy::Skip);
    assert_eq!(names(&skip), ["Mail (code)", "Bank", "Wifi code"]);
    assert!(skip.iter().all(|i| i.replaces.is_none()));
    let replace = preview.plan(Policy::Replace);
    assert_eq!(
        names(&replace),
        ["Mail", "Mail (code)", "Bank", "Wifi code"]
    );
    assert_eq!(replace[0].replaces.as_deref(), Some("a"));
    assert!(replace[1..].iter().all(|i| i.replaces.is_none()));
    let both = preview.plan(Policy::KeepBoth);
    assert_eq!(both.len(), 4);
    assert!(both.iter().all(|i| i.replaces.is_none()));
    assert_eq!(Policy::default(), Policy::Skip);
    assert_eq!(Policy::ALL.len(), 3);
}

#[test]
fn what_is_not_a_file_that_is_read_is_said() {
    let scratch = Scratch::new("errors");
    let missing = scratch.0.join("nothing").display().to_string();
    assert!(prep(&missing, &[]).unwrap_err().contains("No such file"));
    assert_eq!(prep("  ", &[]).unwrap_err(), "no file was named");
    let folder = scratch.0.display().to_string();
    assert_eq!(prep(&folder, &[]).unwrap_err(), "it is not a file");
    let text = scratch.file("other.txt", "hello");
    assert_eq!(
        prep(&text, &[]).unwrap_err(),
        "it is not a file of a format that is read"
    );
}

#[test]
fn a_home_is_the_home_of_the_user() {
    let home = std::env::var("HOME").unwrap();
    assert_eq!(
        path_of("~/x.csv").unwrap(),
        PathBuf::from(home).join("x.csv")
    );
    assert_eq!(path_of(" /tmp/x ").unwrap(), PathBuf::from("/tmp/x"));
    assert_eq!(path_of("~x").unwrap(), PathBuf::from("~x"));
}

#[test]
fn a_file_that_is_one_byte_over_what_is_read_is_too_big_and_one_that_is_not_is_not() {
    let scratch = Scratch::new("big");
    let path = scratch.0.join("big.bin");
    let file = fs::File::create(&path).unwrap();
    file.set_len(sysdeck_import::MAX_FILE as u64 + 1).unwrap();
    assert_eq!(
        prep(&path.display().to_string(), &[]).unwrap_err(),
        format!(
            "the file is too big ({} bytes)",
            sysdeck_import::MAX_FILE + 1
        )
    );
    file.set_len(sysdeck_import::MAX_FILE as u64).unwrap();
    assert_eq!(
        prep(&path.display().to_string(), &[]).unwrap_err(),
        "it is not a file of a format that is read",
        "the biggest is read"
    );
}

#[test]
fn only_the_weak_passwords_are_counted_as_weak() {
    let scratch = Scratch::new("weak");
    let text = "url,username,password,totp,extra,name,grouping,fav\n\
https://a.example,u,123456,,,A,,0\n\
https://b.example,u,password,,,B,,0\n\
https://c.example,u,Zr7!kP2#mWq9vL4x,,,C,,0\n";
    let preview = prep(&scratch.file("weak.csv", text), &[]).unwrap();
    assert_eq!(preview.weak, 2);
}

/// `prepare` for a file that is not protected, with the reason of a refusal in words.
fn prep(typed: &str, held: &[Item]) -> Result<Preview, String> {
    prepare(typed, held, None, "", false).map_err(|refused| match refused {
        Refused::Other(reason) => reason,
        other => format!("{other:?}"),
    })
}

#[test]
fn what_opens_a_file_is_a_password_a_key_file_or_both_and_nothing_is_nothing() {
    let scratch = Scratch::new("credentials");
    let key = scratch.file("key.keyx", "key bytes");
    assert!(credentials(None, "").unwrap().is_empty());
    assert!(credentials(Some(""), "  ").unwrap().is_empty());
    let both = credentials(Some("pw"), &key).unwrap();
    assert_eq!(both.password.as_deref().map(String::as_str), Some("pw"));
    assert_eq!(
        both.key_file.as_deref().map(Vec::as_slice),
        Some(&b"key bytes"[..])
    );
    assert!(
        credentials(None, "/nonexistent/key")
            .unwrap_err()
            .contains("No such file")
    );
}

#[test]
fn a_key_file_is_read_up_to_its_limit_and_no_more() {
    let scratch = Scratch::new("bigkey");
    let path = scratch.0.join("key");
    let file = fs::File::create(&path).unwrap();
    file.set_len(sysdeck_import::MAX_KEY_FILE as u64).unwrap();
    assert!(credentials(None, &path.display().to_string()).is_ok());
    file.set_len(sysdeck_import::MAX_KEY_FILE as u64 + 1)
        .unwrap();
    assert_eq!(
        credentials(None, &path.display().to_string()).unwrap_err(),
        "the key file is too big"
    );
}
