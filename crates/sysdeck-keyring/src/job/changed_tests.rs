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
    // What was refused is still in the keyring, to be exported, and not on the disk.
    let names: Vec<_> = snapshot.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["mine"]);

    let (done, _) = rig.ask(Command::Lock).await;
    assert_eq!(done, Ok(Done::Locked));
    let (done, snapshot) = rig.ask(Command::Unlock(Secret::new("correct horse"))).await;
    assert_eq!(done, Ok(Done::Unlocked));
    let names: Vec<_> = snapshot.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["theirs"]);
}
