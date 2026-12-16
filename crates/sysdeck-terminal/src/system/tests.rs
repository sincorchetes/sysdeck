use std::io::Read;

use super::*;

fn run_sized(script: &str, size: Size, act: impl FnOnce(&mut dyn Session)) -> String {
    let spawner = SystemSpawner::command("/bin/sh", ["-c".to_string(), script.to_string()]);
    let mut spawned = spawner.spawn(size, None).unwrap();
    act(spawned.session.as_mut());
    let mut out = String::new();
    let _ = spawned.output.read_to_string(&mut out);
    out
}

fn run(program: &str, args: &[&str]) -> String {
    let spawner = SystemSpawner::command(program, args.iter().map(|a| a.to_string()));
    let mut spawned = spawner.spawn(Size::DEFAULT, None).unwrap();
    let mut out = String::new();
    let _ = spawned.output.read_to_string(&mut out);
    out
}

#[test]
fn the_program_gets_the_size_that_was_asked_for() {
    let out = run_sized("stty size", Size::clamped(10, 30), |_| {});
    assert!(out.contains("10 30"), "{out:?}");
}

#[test]
fn what_is_written_reaches_the_program() {
    let out = run_sized(
        "read line; printf got:%s \"$line\"",
        Size::DEFAULT,
        |session| {
            session.write_all(b"hi\n").unwrap();
        },
    );
    assert!(out.contains("got:hi"), "{out:?}");
}

#[test]
fn a_resize_reaches_the_program() {
    let out = run_sized("read line; stty size", Size::DEFAULT, |session| {
        session.resize(Size::clamped(10, 30)).unwrap();
        session.write_all(b"\n").unwrap();
    });
    assert!(out.contains("10 30"), "{out:?}");
}

#[test]
fn dropping_the_session_ends_the_program_and_reaps_it() {
    let spawner = SystemSpawner::command(
        "/bin/sh",
        ["-c".to_string(), "echo $$; exec sleep 60".to_string()],
    );
    let mut spawned = spawner.spawn(Size::DEFAULT, None).unwrap();
    let mut first_line = Vec::new();
    let mut byte = [0_u8];
    while spawned.output.read(&mut byte).unwrap() == 1 && byte[0] != b'\n' {
        first_line.push(byte[0]);
    }
    let pid = String::from_utf8(first_line).unwrap().trim().to_string();
    let process = std::path::PathBuf::from("/proc").join(pid);
    assert!(process.exists());
    drop(spawned.session);
    assert!(!process.exists(), "killed and reaped, not left as a zombie");
}

#[test]
fn it_runs_the_program_in_a_pty_and_reads_its_output() {
    assert_eq!(run("/bin/sh", &["-c", "printf hi"]), "hi");
}

#[test]
fn the_program_sees_a_terminal_and_the_size() {
    let out = run("/bin/sh", &["-c", "[ -t 1 ] && stty size && echo $TERM"]);
    assert_eq!(out.replace("\r\n", " ").trim(), "24 80 xterm-256color");
}

#[test]
fn a_program_that_cannot_start_is_an_error() {
    let spawner = SystemSpawner::command("/nonexistent/shell", []);
    assert!(spawner.spawn(Size::DEFAULT, None).is_err());
}

#[test]
fn the_program_starts_in_the_folder_it_is_given() {
    let spawner = SystemSpawner::command("/bin/sh", ["-c".to_string(), "pwd".to_string()]);
    let mut spawned = spawner
        .spawn(Size::DEFAULT, Some(Path::new("/etc")))
        .unwrap();
    let mut out = String::new();
    let _ = spawned.output.read_to_string(&mut out);
    assert_eq!(out.trim(), "/etc");
}

#[test]
fn the_session_says_its_folder_and_the_shell_in_front_is_named_by_it() {
    let spawner = SystemSpawner::command("/bin/sh", ["-c".to_string(), "sleep 30".to_string()]);
    let spawned = spawner
        .spawn(Size::DEFAULT, Some(Path::new("/etc")))
        .unwrap();
    assert_eq!(
        spawned.session.directory().as_deref(),
        Some(Path::new("/etc"))
    );
    assert_eq!(spawned.session.title().as_deref(), Some("etc"));
}

/// What a shell started with `spawner` says `SYSDECK_DEPTH` is.
fn depth_seen_by(spawner: &SystemSpawner) -> String {
    let mut spawned = spawner.spawn(Size::DEFAULT, None).unwrap();
    let mut out = String::new();
    let _ = spawned.output.read_to_string(&mut out);
    out.trim().to_owned()
}

fn print_the_depth() -> Vec<String> {
    vec![
        "-c".to_string(),
        "printf %s \"${SYSDECK_DEPTH-unset}\"".to_string(),
    ]
}

#[test]
fn the_shell_of_the_panel_is_told_it_is_one_level_deeper_than_the_program_that_started_it() {
    let mut spawner = SystemSpawner::command("/bin/sh", print_the_depth());
    spawner.marks_nesting = true;
    let own = std::env::var(nesting::VARIABLE).ok();
    let expected = nesting::shell_depth(own.as_deref()).to_string();
    assert_eq!(depth_seen_by(&spawner), expected);
}

#[test]
fn a_program_that_the_window_starts_is_not_marked_and_keeps_what_it_inherits() {
    let spawner = SystemSpawner::command("/bin/sh", print_the_depth());
    let inherited = std::env::var(nesting::VARIABLE).unwrap_or_else(|_| "unset".to_owned());
    assert_eq!(depth_seen_by(&spawner), inherited);
}

#[test]
fn only_the_login_shell_marks_what_it_starts() {
    assert!(SystemSpawner::login_shell().marks_nesting);
    assert!(!SystemSpawner::command("/bin/sh", []).marks_nesting);
}

#[test]
fn only_an_absolute_executable_file_is_a_shell() {
    assert!(is_executable(Path::new("/bin/sh")));
    assert!(!is_executable(Path::new("sh")));
    assert!(!is_executable(Path::new("/etc/passwd")));
    assert!(!is_executable(Path::new("/tmp")));
}

/// A folder of our own that goes away when the test ends, also when it fails.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("sysdeck-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_address_reaches_the_opener_as_its_only_argument() {
    let scratch = Scratch::new("opener");
    let (script, said) = (scratch.0.join("open"), scratch.0.join("said"));
    let body = format!(
        "#!/bin/sh\nprintf '%s:%s' \"$#\" \"$1\" > '{}'\n",
        said.display()
    );
    std::fs::write(&script, body).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let spawner = SystemSpawner::command("/bin/sh", []).opening_with(&script);
    spawner.open_link("https://example.org/a?b=1&c=2").unwrap();
    let mut heard = String::new();
    for _ in 0..200 {
        heard = std::fs::read_to_string(&said).unwrap_or_default();
        if !heard.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert_eq!(heard, "1:https://example.org/a?b=1&c=2");
}

#[test]
fn what_is_not_a_web_address_is_never_handed_to_the_opener() {
    let spawner = SystemSpawner::command("/bin/sh", []).opening_with("/bin/sh");
    for url in ["file:///etc/passwd", "--help", "https://a.io/\n", ""] {
        let error = spawner.open_link(url).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{url:?}");
    }
    assert!(spawner.open_link("https://a.io").is_ok());
}

#[test]
fn an_opener_that_is_not_there_is_an_error_not_a_panic() {
    let spawner = SystemSpawner::command("/bin/sh", []).opening_with("/nonexistent/open");
    assert!(spawner.open_link("https://a.io").is_err());
}

#[test]
fn the_opener_is_xdg_open_unless_told_otherwise() {
    assert_eq!(
        SystemSpawner::login_shell().opener,
        PathBuf::from("xdg-open")
    );
}
