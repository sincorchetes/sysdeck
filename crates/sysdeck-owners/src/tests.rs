use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
    sync::Arc,
};

use sysdeck_testutil::PrivateBus;

use super::*;

/// The names this test says are owners.
const NAMES: &[&str] = &["sysdeck", "sysdeck-window"];

/// This user: the one whose files the tests make, standing in for root.
fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

/// A folder of ours that is removed when the test is over.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-owners-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// A `/proc` with process 7 running the file `name`, which has `file` as its mode, in a folder
    /// that has `folder` as its mode.
    fn process(&self, name: &str, file: u32, folder: u32) {
        let bin = self.0.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let exe = bin.join(name);
        fs::write(&exe, b"x").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(file)).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(folder)).unwrap();
        let proc = self.0.join("7");
        fs::create_dir_all(&proc).unwrap();
        let _ = fs::remove_file(proc.join("exe"));
        symlink(&exe, proc.join("exe")).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::set_permissions(self.0.join("bin"), fs::Permissions::from_mode(0o755));
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn not_owner(result: Result<(), Denied>) -> bool {
    matches!(result, Err(Denied::NotOwner(_)))
}

#[test]
fn each_owner_by_name_in_a_folder_that_only_the_trusted_user_writes_is_let_in() {
    for name in NAMES {
        let scratch = Scratch::new(name);
        scratch.process(name, 0o755, 0o755);
        assert_eq!(of_process(&scratch.0, 7, me(), NAMES), Ok(()), "{name}");
    }
}

#[test]
fn a_program_with_another_name_is_not_an_owner_however_safe_its_file() {
    for name in [
        "python3",
        "sysdeck-keyringd",
        "sysdeck-extra",
        "xsysdeck",
        "Sysdeck",
    ] {
        let scratch = Scratch::new("other");
        scratch.process(name, 0o755, 0o755);
        assert!(not_owner(of_process(&scratch.0, 7, me(), NAMES)), "{name}");
    }
}

#[test]
fn a_file_that_is_not_the_one_at_its_path_is_not_an_owner() {
    // What a mount of the user's own does: the link names the path of an owner, and what runs
    // is another file, as well kept as an owner's.
    let scratch = Scratch::new("elsewhere");
    scratch.process("sysdeck", 0o755, 0o755);
    assert_eq!(of_process(&scratch.0, 7, me(), NAMES), Ok(()));
    let other = scratch.0.join("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("busctl"), b"y").unwrap();
    let named = scratch.0.join("bin").join("sysdeck");
    fs::remove_file(&named).unwrap();
    symlink(other.join("busctl"), &named).unwrap();
    assert!(not_owner(of_process(&scratch.0, 7, me(), NAMES)));
}

#[test]
fn a_binary_that_was_replaced_while_it_ran_is_not_an_owner_and_nothing_after_the_name_is_ignored() {
    let scratch = Scratch::new("deleted");
    scratch.process("sysdeck (deleted)", 0o755, 0o755);
    assert!(not_owner(of_process(&scratch.0, 7, me(), NAMES)));
    let scratch = Scratch::new("deleted-twice");
    scratch.process("sysdeck (deleted) (deleted)", 0o755, 0o755);
    assert!(not_owner(of_process(&scratch.0, 7, me(), NAMES)));
    let scratch = Scratch::new("deleted-prefix");
    scratch.process("(deleted)sysdeck", 0o755, 0o755);
    assert!(not_owner(of_process(&scratch.0, 7, me(), NAMES)));
}

#[test]
fn a_file_that_the_group_or_anyone_can_write_is_not_an_owner() {
    for mode in [0o775, 0o757, 0o777, 0o770] {
        let scratch = Scratch::new("file");
        scratch.process("sysdeck", mode, 0o755);
        assert!(
            not_owner(of_process(&scratch.0, 7, me(), NAMES)),
            "{mode:o}"
        );
    }
}

#[test]
fn a_folder_that_the_group_or_anyone_can_write_is_not_an_owner() {
    for mode in [0o775, 0o757, 0o777] {
        let scratch = Scratch::new("folder");
        scratch.process("sysdeck", 0o755, mode);
        assert!(
            not_owner(of_process(&scratch.0, 7, me(), NAMES)),
            "{mode:o}"
        );
    }
}

#[test]
fn a_file_of_another_user_than_the_trusted_one_is_not_an_owner() {
    let scratch = Scratch::new("user");
    scratch.process("sysdeck", 0o755, 0o755);
    assert!(not_owner(of_process(&scratch.0, 7, me() + 1, NAMES)));
}

#[test]
fn a_process_that_is_not_there_cannot_be_told() {
    let scratch = Scratch::new("gone");
    assert_eq!(
        of_process(&scratch.0, 99, me(), NAMES),
        Err(Denied::Unknown)
    );
}

#[test]
fn what_a_refused_program_is_told_names_it_without_saying_more() {
    let text = reason(&Denied::NotOwner("/usr/bin/evil".into()));
    assert_eq!(text, "/usr/bin/evil is not a program of sysdeck");
    assert_eq!(reason(&Denied::Unknown), "the program could not be told");
}

#[tokio::test(flavor = "multi_thread")]
async fn on_the_bus_a_program_of_the_user_is_found_out_and_refused() {
    let bus = PrivateBus::start();
    let connection = bus.connect().await;
    let name = connection.unique_name().unwrap().to_string();
    let (ours, theirs) = crate::channel::pair().unwrap();
    std::thread::spawn(move || serve::serve(&theirs, Path::new("/proc"), me(), NAMES));
    let owners = OnTheBus::new(bus.connect().await, Arc::new(Probe::over(ours, None)));
    // This test is a program of the user, and is not called `sysdeck`.
    let refused = owners.check(&name).await;
    assert!(not_owner(refused));
    assert_eq!(owners.check(":1.9999").await, Err(Denied::Unknown));
    assert_eq!(owners.check("not a name").await, Err(Denied::Unknown));
}

/// The call is polled by the executor of zbus in a service, which is not a tokio runtime.
#[test]
fn a_check_does_not_need_a_tokio_runtime_to_be_polled() {
    let bus = PrivateBus::start();
    let (ours, theirs) = crate::channel::pair().unwrap();
    std::thread::spawn(move || serve::serve(&theirs, Path::new("/proc"), me(), NAMES));
    let (connection, stranger) =
        zbus::block_on(async { (bus.connect().await, bus.connect().await) });
    let name = stranger.unique_name().unwrap().to_string();
    let owners = OnTheBus::new(connection, Arc::new(Probe::over(ours, None)));
    assert!(not_owner(zbus::block_on(owners.check(&name))));
}

#[tokio::test]
async fn everyone_is_let_in_only_where_the_tests_say_so() {
    assert_eq!(Everyone.check(":1.1").await, Ok(()));
}
