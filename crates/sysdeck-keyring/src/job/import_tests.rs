//! The import against the real service: a file is read, counted against what is there, and
//! written in one go.

use std::fs;

use super::tests::{Rig, added, rig};
use super::*;
use crate::import::{Policy, Preview};

const FILE: &str = "url,username,password,totp,extra,name,grouping,fav\n\
https://mail.example,ana,hunter2,JBSWY3DPEHPK3PXP,,Mail,,0\n\
https://bank.example,ana,Zr7!kP2#mWq9vL4x,,,Bank,,0\n";

struct File(std::path::PathBuf);

impl File {
    fn new(label: &str, text: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "sysdeck-keyring-{label}-{}.csv",
            std::process::id()
        ));
        fs::write(&path, text).unwrap();
        Self(path)
    }

    fn path(&self) -> String {
        self.0.display().to_string()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn read_command(path: String) -> Command {
    Command::ReadImport {
        path,
        password: None,
        key_file: String::new(),
        confirmed: false,
    }
}

async fn read(rig: &mut Rig, file: &File) -> Preview {
    let (done, _) = rig.ask(read_command(file.path())).await;
    match done {
        Ok(Done::Prepared(preview)) => *preview,
        other => panic!("a preview was expected: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_read_against_what_is_there_and_nothing_is_written_by_reading() {
    let mut rig = rig("import-read").await;
    rig.made().await;
    let file = File::new("read", FILE);
    let preview = read(&mut rig, &file).await;
    assert_eq!(preview.candidates.len(), 3);
    assert_eq!((preview.codes, preview.present), (1, 0));
    let (_, snapshot) = rig.ask(Command::Refresh).await;
    assert!(snapshot.items.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_written_is_what_the_choice_says_in_one_go() {
    let mut rig = rig("import-write").await;
    rig.made().await;
    let id = added(&mut rig, "password", "Mail", "old").await;
    // The same name, user and address as the first of the file.
    let command = Command::Change {
        id: id.clone(),
        fields: Fields {
            name: "Mail".into(),
            attributes: [
                ("user".to_owned(), "ana".to_owned()),
                ("url".to_owned(), "https://mail.example".to_owned()),
            ]
            .into(),
            secret: None,
            notes: None,
        },
    };
    assert!(rig.ask(command).await.0.is_ok());
    let file = File::new("write", FILE);
    let preview = read(&mut rig, &file).await;
    assert_eq!(preview.present, 1);
    let items = preview.plan(Policy::Replace);
    let (done, snapshot) = rig.ask(Command::Import { items }).await;
    assert_eq!(
        done,
        Ok(Done::Imported {
            added: 2,
            replaced: 1
        })
    );
    let mut names: Vec<&str> = snapshot.items.iter().map(|i| i.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Bank", "Mail", "Mail (code)"]);
    assert!(
        snapshot.items.iter().any(|i| i.id == id),
        "the id stays when it is replaced"
    );
    let copy = Command::Copy {
        id,
        name: "Mail".into(),
        code: false,
    };
    let (done, _) = rig.ask(copy).await;
    assert!(matches!(done, Ok(Done::Copied { text, .. }) if text.as_str() == "hunter2"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_not_one_is_a_failure_that_says_why_and_a_locked_keyring_takes_none() {
    let mut rig = rig("import-fail").await;
    rig.made().await;
    let (done, _) = rig.ask(read_command("/nonexistent/x.csv".into())).await;
    assert!(
        matches!(&done, Err(Failure::Import(why)) if why.contains("No such file")),
        "{done:?}"
    );
    let other = File::new("other", "hello");
    let (done, _) = rig.ask(read_command(other.path())).await;
    assert_eq!(
        done,
        Err(Failure::Import(
            "it is not a file of a format that is read".into()
        ))
    );
    assert!(rig.ask(Command::Lock).await.0.is_ok());
    let (done, _) = rig.ask(read_command(other.path())).await;
    assert_eq!(done, Err(Failure::Locked));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_exported_opens_with_its_password_and_is_what_is_in_the_keyring() {
    let mut rig = rig("export").await;
    rig.made().await;
    added(&mut rig, "password", "Mail", "hunter2").await;
    added(&mut rig, "secret", "Note", "a secret").await;
    let path = std::env::temp_dir().join(format!(
        "sysdeck-keyring-export-{}.kdbx",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);
    let export = Command::Export {
        path: path.display().to_string(),
        password: Secret::new("the file password"),
    };
    let (done, _) = rig.ask(export.clone()).await;
    assert_eq!(done, Ok(Done::Exported { count: 2 }));
    let bytes = fs::read(&path).unwrap();
    let credentials = sysdeck_import::Credentials::with_password("the file password");
    let read = sysdeck_import::read_with(&bytes, None, &credentials).unwrap();
    let mut names: Vec<&str> = read.entries.iter().map(|e| e.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Mail", "Note"]);
    let mail = read.entries.iter().find(|e| e.name == "Mail").unwrap();
    assert_eq!(mail.secret.as_str(), "hunter2");
    assert_eq!(mail.attributes["user"], "ana");
    // Again, to the same place: it is not written over.
    let (done, _) = rig.ask(export).await;
    assert_eq!(
        done,
        Err(Failure::Export("there is a file there already".into()))
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let _ = fs::remove_file(&path);
}
