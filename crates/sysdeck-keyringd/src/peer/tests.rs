use std::{fs, os::unix::fs::symlink, path::PathBuf};

use sysdeck_testutil::PrivateBus;

use super::*;

/// A folder of ours that is removed when the test is over.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-peer-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// A `/proc` with one process, `pid`, whose executable is a file holding `content`.
    fn process(&self, pid: u32, content: &[u8]) -> PathBuf {
        let exe = self.0.join(format!("program-{pid}"));
        fs::write(&exe, content).unwrap();
        let folder = self.0.join(pid.to_string());
        fs::create_dir_all(&folder).unwrap();
        let _ = fs::remove_file(folder.join("exe"));
        symlink(&exe, folder.join("exe")).unwrap();
        exe
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

#[test]
fn a_program_is_its_path_and_the_hash_of_what_the_file_holds() {
    let scratch = Scratch::new("program");
    let exe = scratch.process(41, b"abc");
    let program = of_process(&scratch.0, 41).unwrap();
    assert_eq!(program.exe, exe.to_str().unwrap());
    assert_eq!(program.hash, ABC);
}

#[test]
fn a_binary_that_is_replaced_is_another_program() {
    let scratch = Scratch::new("replaced");
    scratch.process(42, b"abc");
    let before = of_process(&scratch.0, 42).unwrap();
    scratch.process(42, b"abd");
    let after = of_process(&scratch.0, 42).unwrap();
    assert_eq!(before.exe, after.exe);
    assert_ne!(before.hash, after.hash);
}

#[test]
fn a_process_that_is_not_there_is_gone() {
    let scratch = Scratch::new("gone");
    assert_eq!(of_process(&scratch.0, 7), Err(Unknown::Gone));
}

#[test]
fn an_executable_that_cannot_be_opened_is_unreadable() {
    let scratch = Scratch::new("dangling");
    let folder = scratch.0.join("9");
    fs::create_dir_all(&folder).unwrap();
    symlink(scratch.0.join("nowhere"), folder.join("exe")).unwrap();
    assert_eq!(of_process(&scratch.0, 9), Err(Unknown::Unreadable));
}

#[test]
fn the_file_is_hashed_up_to_the_most_and_not_one_byte_more() {
    let scratch = Scratch::new("most");
    let exe = scratch.process(43, b"abcdefghij");
    let open = || File::open(&exe).unwrap();
    assert!(hash_up_to(open(), 10).is_ok());
    assert_eq!(hash_up_to(open(), 9), Err(Unknown::Unreadable));
    assert!(hash_up_to(open(), 11).is_ok());
    assert_eq!(MOST_EXECUTABLE, 268_435_456);
}

#[test]
fn a_path_that_cannot_be_kept_is_refused() {
    let long = |len: usize| PathBuf::from(format!("/{}", "a".repeat(len - 1)));
    assert!(kept_path(&long(MOST_PATH)).is_ok());
    assert_eq!(kept_path(&long(MOST_PATH + 1)), Err(Unknown::Unreadable));
    assert_eq!(kept_path(Path::new("")), Err(Unknown::Unreadable));
    assert_eq!(kept_path(Path::new("/a\nb")), Err(Unknown::Unreadable));
    assert_eq!(kept_path(Path::new("/bin/ls")).unwrap(), "/bin/ls");
    use std::os::unix::ffi::OsStrExt;
    let not_text = Path::new(std::ffi::OsStr::from_bytes(b"/bin/\xff"));
    assert_eq!(kept_path(not_text), Err(Unknown::Unreadable));
}

#[test]
fn this_very_process_is_found_in_the_real_proc() {
    let program = of_process(Path::new("/proc"), std::process::id()).unwrap();
    assert_eq!(
        program.exe,
        std::env::current_exe().unwrap().to_str().unwrap()
    );
    assert_eq!(program.hash.len(), 64);
    assert!(program.hash.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn only_the_whole_map_of_users_is_the_namespace_of_the_machine() {
    assert!(is_whole_map("         0          0 4294967295\n"));
    assert!(is_whole_map("0 0 4294967295"));
    for other in [
        "",
        "1000 1000 1\n",
        "0 1000 1\n",
        "0 0 1000\n",
        "0 0 4294967295\n1000 1000 1\n",
        "0 0 4294967295 7\n",
        "x",
    ] {
        assert!(!is_whole_map(other), "{other:?}");
    }
}

#[test]
fn the_probe_reads_the_map_of_this_very_process() {
    let map = std::fs::read_to_string("/proc/self/uid_map").unwrap();
    assert_eq!(can_tell_programs(), is_whole_map(&map));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bus_says_which_process_a_connection_is() {
    let bus = PrivateBus::start();
    let client = bus.connect().await;
    let peers = OnTheBus(bus.connect().await);
    let name = client.unique_name().unwrap().to_string();
    let program = peers.identify(&name).await.unwrap();
    assert_eq!(
        program,
        of_process(Path::new("/proc"), std::process::id()).unwrap()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_not_a_connection_is_gone() {
    let bus = PrivateBus::start();
    let peers = OnTheBus(bus.connect().await);
    for name in [":1.99999", "not a name", "", "org.freedesktop.nobody"] {
        assert_eq!(peers.identify(name).await, Err(Unknown::Gone), "{name:?}");
    }
}
