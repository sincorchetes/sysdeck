use std::{
    os::unix::fs::PermissionsExt,
    sync::{Arc, Barrier},
    thread,
};

use sysdeck_testutil::TempDir;

use super::*;

fn store(dir: &TempDir) -> Store {
    Store(dir.path().join("sysctl"))
}

fn listed(store: &Store, name: &str) -> Listed {
    store
        .list()
        .into_iter()
        .find(|p| p.name == name)
        .expect(name)
}

fn without_swappiness() -> Settings {
    let mut settings = builtin("laptop").unwrap();
    settings.remove("vm.swappiness");
    settings
}

#[test]
fn a_profile_is_made_changed_and_deleted_and_never_replaced_by_making_it() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    let settings = builtin("laptop").unwrap();
    store.create("mine", &settings).unwrap();
    assert!(store.create("mine", &settings).is_err());
    assert!(store.create("laptop", &settings).is_err());
    assert!(store.create("../x", &settings).is_err());
    let seen = listed(&store, "mine").seen;
    let changed = without_swappiness();
    store.save("mine", &changed, Some(&seen)).unwrap();
    let after = listed(&store, "mine");
    assert_eq!(after.settings, changed);
    store.delete("mine", Some(&after.seen)).unwrap();
    assert!(store.list().is_empty());
}

#[test]
fn a_save_over_a_profile_that_changed_since_it_was_listed_is_refused() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    store.create("mine", &builtin("laptop").unwrap()).unwrap();
    let seen = listed(&store, "mine").seen;
    // Another panel, or a hand, saves in between.
    let theirs = without_swappiness();
    store
        .save("mine", &theirs, Some(&listed(&store, "mine").seen))
        .unwrap();
    let refused = store.save("mine", &builtin("server").unwrap(), Some(&seen));
    assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
    assert_eq!(listed(&store, "mine").settings, theirs);
}

#[test]
fn an_edit_in_place_of_the_same_size_is_a_change_too() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    store.create("mine", &builtin("laptop").unwrap()).unwrap();
    let seen = listed(&store, "mine").seen;
    let path = store.0.join("mine.conf");
    let mut text = fs::read(&path).unwrap();
    let last = text.len() - 2;
    text[last] = if text[last] == b'1' { b'2' } else { b'1' };
    fs::write(&path, &text).unwrap();
    let refused = store.save("mine", &without_swappiness(), Some(&seen));
    assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
    assert_eq!(fs::read(&path).unwrap(), text);
}

#[test]
fn a_profile_taken_away_is_not_made_again_by_a_save_nor_deleted_twice() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    store.create("mine", &builtin("laptop").unwrap()).unwrap();
    let seen = listed(&store, "mine").seen;
    store.delete("mine", Some(&seen)).unwrap();
    let again = store.save("mine", &without_swappiness(), Some(&seen));
    assert_eq!(again.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
    assert!(!store.0.join("mine.conf").exists());
    let twice = store.delete("mine", Some(&seen));
    assert_eq!(twice.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
}

#[test]
fn a_delete_over_a_profile_that_changed_is_refused_and_a_profile_never_read_is_not_touched() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    store.create("mine", &builtin("laptop").unwrap()).unwrap();
    let seen = listed(&store, "mine").seen;
    fs::write(store.0.join("mine.conf"), "vm.swappiness = 5\n").unwrap();
    assert!(store.delete("mine", Some(&seen)).is_err());
    assert!(store.0.join("mine.conf").exists());
    assert!(store.delete("mine", None).is_err());
    assert!(store.save("mine", &Settings::new(), None).is_err());
    assert!(store.0.join("mine.conf").exists());
}

#[test]
fn two_saves_from_the_same_reading_leave_one_winner_and_not_a_mixture() {
    let dir = TempDir::new("sysctl");
    let store = Arc::new(store(&dir));
    store.create("mine", &builtin("laptop").unwrap()).unwrap();
    let seen = Arc::new(listed(&store, "mine").seen);
    let start = Arc::new(Barrier::new(2));
    let writers: Vec<_> = ["server", "desktop-realtime"]
        .into_iter()
        .map(|from| {
            let (store, seen, start) = (Arc::clone(&store), Arc::clone(&seen), Arc::clone(&start));
            thread::spawn(move || {
                let settings = builtin(from).unwrap();
                start.wait();
                store
                    .save("mine", &settings, Some(&seen))
                    .map(|()| settings)
            })
        })
        .collect();
    let results: Vec<_> = writers.into_iter().map(|w| w.join().unwrap()).collect();
    // Neither is what was listed, so the one that comes second finds the file changed.
    let winners: Vec<_> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
    assert_eq!(winners.len(), 1, "{results:?}");
    assert_eq!(&listed(&store, "mine").settings, winners[0]);
}

#[test]
fn nothing_is_left_beside_the_profile_and_it_stays_the_users_alone() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    store.create("mine", &builtin("laptop").unwrap()).unwrap();
    let seen = listed(&store, "mine").seen;
    store
        .save("mine", &without_swappiness(), Some(&seen))
        .unwrap();
    let mode = fs::metadata(store.0.join("mine.conf"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let mut left: Vec<_> = fs::read_dir(&store.0)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, [".mine.lock", "mine.conf"]);
    assert_eq!(store.list().len(), 1, "the lock is no profile");
}

#[test]
fn a_failed_save_leaves_the_profile_and_no_temporary_file() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    store.create("mine", &builtin("laptop").unwrap()).unwrap();
    let seen = listed(&store, "mine").seen;
    let temporary = store
        .0
        .join(format!(".mine.conf.{}.new", std::process::id()));
    fs::create_dir(&temporary).unwrap();
    // Something that cannot be taken away stands where the temporary file goes: the save fails
    // and the profile is the one that was listed.
    let saved = store.save("mine", &without_swappiness(), Some(&seen));
    assert!(saved.is_err());
    assert_eq!(listed(&store, "mine").seen, seen);
    assert!(!temporary.is_file());
}

#[test]
fn a_profile_that_cannot_be_read_is_that_error_and_not_a_change() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    store.create("mine", &builtin("laptop").unwrap()).unwrap();
    let seen = listed(&store, "mine").seen;
    fs::remove_file(store.0.join("mine.conf")).unwrap();
    fs::create_dir(store.0.join("mine.conf")).unwrap();
    let saved = store.save("mine", &without_swappiness(), Some(&seen));
    assert_ne!(saved.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
    let deleted = store.delete("mine", Some(&seen));
    assert_ne!(deleted.unwrap_err().kind(), io::ErrorKind::ResourceBusy);
}

#[test]
fn a_file_is_read_up_to_the_most_a_profile_may_be_and_no_further() {
    let dir = TempDir::new("sysctl");
    fs::create_dir_all(dir.path()).unwrap();
    let path = dir.path().join("a.conf");
    fs::write(&path, "#".repeat(MAX_FILE)).unwrap();
    assert_eq!(read_text(&path).unwrap().len(), MAX_FILE);
    fs::write(&path, "#".repeat(MAX_FILE + 1)).unwrap();
    assert!(read_text(&path).is_err());
    assert!(read_text(dir.path()).is_err());
}

#[test]
fn importing_keeps_what_is_allowed_and_names_the_rest() {
    let dir = TempDir::new("sysctl");
    let store = store(&dir);
    fs::create_dir_all(&store.0).unwrap();
    let source = store.0.join("db.txt");
    fs::write(&source, "vm.swappiness=1\nkernel.modprobe=/x\n").unwrap();
    let (name, parsed) = store.import(&source).unwrap();
    assert_eq!(name, "db");
    assert_eq!(parsed.left_out, ["kernel.modprobe"]);
    assert_eq!(store.list()[0].settings.len(), 1);
    fs::write(&source, "kernel.modprobe=/x\n").unwrap();
    assert!(store.import(&source).is_err());
    fs::write(&source, "#".repeat(MAX_FILE + 1)).unwrap();
    assert!(store.import(&source).is_err());
}
