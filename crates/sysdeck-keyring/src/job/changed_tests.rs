//! A file that another service wrote since the keyring was unlocked: the panel is told so by
//! name, what it changed can still be exported, and reading the file again is the way out.

use sysdeck_keyringd::state::{Fields as Stored, State};
use sysdeck_vault::Kind;

use super::tests::{fields, rig};
use super::*;

const LIGHT: sysdeck_vault::crypto::Params = sysdeck_vault::crypto::Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_save_over_a_file_that_changed_is_refused_by_name_and_the_way_out_is_reading_it_again() {
    let mut rig = rig("changed").await;
    rig.made().await;
    // Another service of the same user, unlocked from the same file, writes first.
    let mut other = State::in_folder(&rig.folder).unwrap().with_params(LIGHT);
    let now = std::time::Instant::now();
    other.unlock(b"correct horse", now).unwrap();
    let theirs = Stored {
        name: "theirs".into(),
        attributes: Default::default(),
        secret: "x".to_owned().into(),
        notes: String::new().into(),
    };
    other.add(Kind::Password, theirs, 1, now).unwrap();

    let add = Command::Add {
        kind: "password".into(),
        fields: fields("mine", Some("y")),
    };
    let (done, snapshot) = rig.ask(add).await;
    assert_eq!(done, Err(Failure::Changed));
    // What was refused is not in the list (it is not on the disk): it is kept apart, and the
    // export has it.
    assert!(snapshot.items.is_empty(), "{:?}", snapshot.items);

    let (done, _) = rig.ask(Command::Lock).await;
    assert_eq!(done, Ok(Done::Locked));
    let (done, snapshot) = rig.ask(Command::Unlock(Secret::new("correct horse"))).await;
    assert_eq!(done, Ok(Done::Unlocked));
    let names: Vec<_> = snapshot.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["theirs"]);
}

fn exported_names(path: &std::path::Path) -> Vec<(String, String)> {
    let bytes = std::fs::read(path).unwrap();
    let credentials = sysdeck_import::Credentials::with_password("the file password");
    let read = sysdeck_import::read_with(&bytes, None, &credentials).unwrap();
    let held = read.entries.iter();
    held.map(|e| (e.name.clone(), e.secret.as_str().to_owned()))
        .collect()
}

fn export_to(path: &std::path::Path) -> Command {
    Command::Export {
        path: path.display().to_string(),
        password: Secret::new("the file password"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_export_after_a_refusal_has_what_was_refused_and_after_a_lock_what_the_file_has() {
    let mut rig = rig("changed-export").await;
    rig.made().await;
    let now = std::time::Instant::now();
    let mut other = State::in_folder(&rig.folder).unwrap().with_params(LIGHT);
    other.unlock(b"correct horse", now).unwrap();
    let theirs = Stored {
        name: "theirs".into(),
        attributes: Default::default(),
        secret: "x".to_owned().into(),
        notes: String::new().into(),
    };
    other.add(Kind::Password, theirs, 1, now).unwrap();
    let add = Command::Add {
        kind: "password".into(),
        fields: fields("mine", Some("y")),
    };
    assert_eq!(rig.ask(add).await.0, Err(Failure::Changed));

    let path = std::env::temp_dir().join(format!(
        "sysdeck-keyring-changed-export-{}.kdbx",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        rig.ask(export_to(&path)).await.0,
        Ok(Done::Exported { count: 1 })
    );
    assert_eq!(exported_names(&path), [("mine".to_owned(), "y".to_owned())]);
    std::fs::remove_file(&path).unwrap();

    // After the lock what was refused is gone: the export has what the file has.
    assert_eq!(rig.ask(Command::Lock).await.0, Ok(Done::Locked));
    let unlock = Command::Unlock(Secret::new("correct horse"));
    assert_eq!(rig.ask(unlock).await.0, Ok(Done::Unlocked));
    assert_eq!(
        rig.ask(export_to(&path)).await.0,
        Ok(Done::Exported { count: 1 })
    );
    assert_eq!(
        exported_names(&path),
        [("theirs".to_owned(), "x".to_owned())]
    );
    let _ = std::fs::remove_file(&path);
}
