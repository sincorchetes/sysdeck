use std::{fs, os::unix::fs::symlink, path::PathBuf};

use super::*;

#[test]
fn the_budget_of_a_file_is_eight_seconds_as_installed_and_a_minute_where_nothing_is_optimized() {
    let wanted = if cfg!(debug_assertions) { 60 } else { 8 };
    assert_eq!(BUDGET, Duration::from_secs(wanted));
}

/// A folder of ours that is removed when the test is over.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-programs-{label}-{}", std::process::id()));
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

const ABC: [u8; 32] = [
    0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
    0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
];

fn identified(scratch: &Scratch, pid: u32) -> Result<Program, Unidentified> {
    identify(&scratch.0, pid, BUDGET)
}

#[test]
fn a_program_is_its_path_and_the_hash_of_what_the_file_holds() {
    let scratch = Scratch::new("program");
    let exe = scratch.process(41, b"abc");
    let program = identified(&scratch, 41).unwrap();
    assert_eq!(program.exe, exe.to_str().unwrap());
    assert_eq!(program.hash, ABC);
}

#[test]
fn a_binary_that_is_replaced_is_another_program() {
    let scratch = Scratch::new("replaced");
    scratch.process(42, b"abc");
    let before = identified(&scratch, 42).unwrap();
    scratch.process(42, b"abd");
    let after = identified(&scratch, 42).unwrap();
    assert_eq!(before.exe, after.exe);
    assert_ne!(before.hash, after.hash);
}

#[test]
fn a_process_that_is_not_there_is_gone() {
    let scratch = Scratch::new("gone");
    assert_eq!(identified(&scratch, 7), Err(Unidentified::Gone));
}

#[test]
fn an_executable_that_cannot_be_opened_is_unreadable() {
    let scratch = Scratch::new("dangling");
    let folder = scratch.0.join("9");
    fs::create_dir_all(&folder).unwrap();
    symlink(scratch.0.join("nowhere"), folder.join("exe")).unwrap();
    assert_eq!(identified(&scratch, 9), Err(Unidentified::Unreadable));
}

#[test]
fn the_file_is_hashed_up_to_the_most_and_not_one_byte_more() {
    let scratch = Scratch::new("most");
    let exe = scratch.process(43, b"abcdefghij");
    let open = || File::open(&exe).unwrap();
    assert!(hash_up_to(open(), 10, BUDGET).is_ok());
    assert_eq!(hash_up_to(open(), 9, BUDGET), Err(Unidentified::Unreadable));
    assert!(hash_up_to(open(), 11, BUDGET).is_ok());
    assert_eq!(MOST_EXECUTABLE, 268_435_456);
}

#[test]
fn a_file_that_takes_longer_than_the_budget_is_given_up() {
    let scratch = Scratch::new("slow");
    let exe = scratch.process(44, b"abc");
    let file = File::open(&exe).unwrap();
    assert_eq!(
        hash_up_to(file, MOST_EXECUTABLE, Duration::ZERO),
        Err(Unidentified::Unreadable)
    );
}

#[test]
fn a_path_that_cannot_be_kept_is_refused() {
    let long = |len: usize| PathBuf::from(format!("/{}", "a".repeat(len - 1)));
    assert!(kept_path(&long(MOST_PATH)).is_ok());
    assert_eq!(
        kept_path(&long(MOST_PATH + 1)),
        Err(Unidentified::Unreadable)
    );
    assert_eq!(kept_path(Path::new("")), Err(Unidentified::Unreadable));
    assert_eq!(kept_path(Path::new("/a\nb")), Err(Unidentified::Unreadable));
    assert_eq!(kept_path(Path::new("/bin/ls")).unwrap(), "/bin/ls");
    use std::os::unix::ffi::OsStrExt;
    let not_text = Path::new(std::ffi::OsStr::from_bytes(b"/bin/\xff"));
    assert_eq!(kept_path(not_text), Err(Unidentified::Unreadable));
}

#[test]
fn this_very_process_is_found_in_the_real_proc() {
    let program = identify(Path::new("/proc"), std::process::id(), BUDGET).unwrap();
    assert_eq!(
        program.exe,
        std::env::current_exe().unwrap().to_str().unwrap()
    );
}

#[test]
fn a_file_is_told_up_to_the_most_and_not_one_byte_more() {
    let scratch = Scratch::new("size");
    scratch.process(45, b"abcdefghij");
    assert!(identify_at_most(&scratch.0, 45, BUDGET, 10).is_ok());
    assert_eq!(
        identify_at_most(&scratch.0, 45, BUDGET, 9),
        Err(Unidentified::Unreadable)
    );
    assert!(identify_at_most(&scratch.0, 45, BUDGET, 11).is_ok());
}
