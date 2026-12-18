//! `Store::update` against a file that another writer changes under it.

use std::{fs, os::unix::fs::PermissionsExt, sync::Arc, thread};

use super::{file::ATTEMPTS, tests::Scratch, *};

fn put(store: &Store, text: &str) {
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), text).unwrap();
}

#[test]
fn a_change_made_by_another_writer_after_the_read_is_not_lost() {
    let scratch = Scratch::new();
    let store = scratch.store();
    store.update(|c| c.set_enabled("vpn", false)).unwrap();
    let mut attempts = 0;
    store
        .update_observed(
            |c| {
                attempts += 1;
                c.folded = true;
            },
            |attempt| {
                if attempt == 0 {
                    put(&store, "disabled = [\"vpn\", \"wifi\"]\n");
                }
            },
        )
        .unwrap();
    let config = store.load().config;
    assert!(config.folded);
    assert_eq!(config.disabled, ["vpn", "wifi"]);
    assert_eq!(attempts, 2);
}

#[test]
fn a_file_that_never_stops_changing_is_an_error_after_a_bounded_number_of_tries() {
    let scratch = Scratch::new();
    let store = scratch.store();
    store.update(|c| c.folded = false).unwrap();
    let mut tries = 0;
    let result = store.update_observed(
        |_| tries += 1,
        |attempt| put(&store, &format!("profile = \"p{attempt}\"\n")),
    );
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
    assert_eq!(tries, ATTEMPTS);
    let last = format!("p{}", ATTEMPTS - 1);
    assert_eq!(store.load().config.profile.as_deref(), Some(last.as_str()));
}

#[test]
fn a_file_that_did_not_change_is_written_at_the_first_try_and_stays_private() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let mut tries = 0;
    let change = |c: &mut Config| {
        tries += 1;
        c.folded = true;
    };
    store.update_observed(change, |_| {}).unwrap();
    assert_eq!(tries, 1);
    let mode = fs::metadata(store.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let leftovers: Vec<_> = fs::read_dir(store.path().parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().into_string().unwrap())
        .filter(|name| name.starts_with(".config.toml.") && !name.ends_with(".lock"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn a_file_that_cannot_be_understood_is_kept_as_it_was_last_found() {
    let scratch = Scratch::new();
    let store = scratch.store();
    put(&store, "not toml [");
    store
        .update_observed(
            |c| c.folded = true,
            |attempt| {
                if attempt == 0 {
                    put(&store, "still not toml [");
                }
            },
        )
        .unwrap();
    let kept = store.path().with_extension("toml.broken");
    assert_eq!(fs::read_to_string(kept).unwrap(), "still not toml [");
    assert!(store.load().config.folded);
}

#[test]
fn writers_that_take_turns_never_undo_each_other() {
    let scratch = Scratch::new();
    let store = Arc::new(scratch.store());
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let workers: Vec<_> = ids
        .iter()
        .map(|&id| {
            let store = Arc::clone(&store);
            thread::spawn(move || store.update(|c| c.set_enabled(id, false)).unwrap())
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    assert_eq!(store.load().config.disabled, ids);
}

fn temporaries(store: &Store) -> Vec<String> {
    fs::read_dir(store.path().parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().into_string().unwrap())
        .filter(|name| name.starts_with(".config.toml.") && !name.ends_with(".lock"))
        .collect()
}

#[test]
fn a_write_that_found_the_file_changed_leaves_no_temporary_file() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let _ = store.update_observed(
        |_| {},
        |attempt| put(&store, &format!("profile = \"p{attempt}\"\n")),
    );
    assert_eq!(temporaries(&store), Vec::<String>::new());
}

#[test]
fn a_file_that_cannot_be_opened_is_a_problem_not_an_empty_file() {
    let scratch = Scratch::new();
    let store = scratch.store();
    put(&store, "folded = true\n");
    fs::set_permissions(store.path(), fs::Permissions::from_mode(0o000)).unwrap();
    let loaded = store.load();
    fs::set_permissions(store.path(), fs::Permissions::from_mode(0o600)).unwrap();
    assert!(loaded.problem.is_some());
    assert!(!loaded.config.folded);
}

#[test]
fn a_file_of_exactly_the_most_bytes_is_read_and_one_byte_more_is_not() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let fill = |size: usize| format!("# {}\n", "x".repeat(size - 3));
    put(&store, &fill(MAX_BYTES as usize));
    assert_eq!(store.load().problem, None);
    put(&store, &fill(MAX_BYTES as usize + 1));
    assert!(store.load().problem.is_some());
}
