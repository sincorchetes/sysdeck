use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use sysdeck_import::{Credentials, read_with};
use zeroize::Zeroizing;

use super::*;

const CHEAP: Cost = Cost {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-export-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn at(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn records() -> Vec<Record> {
    let one = |kind: &str, name: &str| Record {
        kind: kind.into(),
        name: name.into(),
        attributes: Default::default(),
        secret: Zeroizing::new("s3cret".into()),
        notes: Zeroizing::default(),
    };
    vec![
        one("password", "Mail"),
        one("network", "Wifi"),
        one("secret", "Note"),
    ]
}

#[test]
fn the_file_is_written_for_the_user_alone_and_opens_with_the_password() {
    let scratch = Scratch::new("write");
    let path = scratch.at("out.kdbx");
    assert_eq!(
        write(&path, &records(), "pw", CHEAP),
        Ok(2),
        "the network one is not counted"
    );
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let bytes = fs::read(&path).unwrap();
    let read = read_with(&bytes, None, &Credentials::with_password("pw")).unwrap();
    assert_eq!(read.entries.len(), 2);
}

#[test]
fn a_file_that_is_there_is_never_written_over() {
    let scratch = Scratch::new("exists");
    let path = scratch.at("out.kdbx");
    fs::write(&path, "mine").unwrap();
    assert_eq!(
        write(&path, &records(), "pw", CHEAP).unwrap_err(),
        "there is a file there already"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
}

#[test]
fn a_place_that_cannot_be_written_and_a_missing_password_are_said() {
    let scratch = Scratch::new("errors");
    assert!(
        write(&scratch.at("no/such/dir/out.kdbx"), &records(), "pw", CHEAP)
            .unwrap_err()
            .contains("No such file")
    );
    assert_eq!(
        write(&scratch.at("a.kdbx"), &records(), "", CHEAP).unwrap_err(),
        "a password is needed to protect the file"
    );
    assert!(
        !PathBuf::from(scratch.at("a.kdbx")).exists(),
        "nothing is left behind"
    );
    assert_eq!(
        write("  ", &records(), "pw", CHEAP).unwrap_err(),
        "no file was named"
    );
}
