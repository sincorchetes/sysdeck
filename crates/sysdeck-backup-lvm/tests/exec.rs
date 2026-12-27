#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::time::{Duration, Instant};

use sysdeck_backup_lvm::Exec;
use sysdeck_backup_proc::ToolDirs;
use sysdeck_backup_snap::RunnerError;

fn sh(deadline_ms: u64) -> Exec {
    Exec::new(
        &ToolDirs::one(Path::new("/bin")),
        Duration::from_millis(deadline_ms),
    )
}

fn say(exec: &Exec, script: &str) -> Result<(bool, String), RunnerError> {
    exec.run("sh", &["-c", script])
        .map(|out| (out.ok, out.stdout))
}

#[test]
fn a_command_says_what_it_printed_and_how_it_ended() {
    let exec = sh(5000);
    assert_eq!(say(&exec, "echo hi"), Ok((true, "hi\n".into())));
    assert_eq!(say(&exec, "echo no; exit 3"), Ok((false, "no\n".into())));
}

#[test]
fn the_environment_is_clean_and_the_program_is_only_looked_for_in_its_folder() {
    let exec = sh(5000);
    assert_eq!(
        say(&exec, "echo \"[$LC_ALL][$HOME][$PATH]\""),
        Ok((true, "[C][][/bin]\n".into()))
    );
    assert!(say(&exec, "echo [$(echo x 2>&1)]").unwrap().0);
    assert!(exec.run("no-such-program", &[]).is_err());
    assert!(
        exec.run("../bin/sh", &["-c", "true"]).is_ok(),
        "a path inside the folder is still the folder"
    );
}

#[test]
fn a_command_that_does_not_end_is_stopped_at_the_deadline() {
    let exec = sh(300);
    let started = Instant::now();
    assert_eq!(
        say(&exec, "while :; do :; done"),
        Err(RunnerError::TimedOut)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_command_that_prints_more_than_the_cap_fails_and_does_not_fill_memory() {
    let exec = sh(10_000);
    let flood =
        "while :; do echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa; done";
    assert_eq!(say(&exec, flood), Err(RunnerError::Failed));
}

#[test]
fn output_that_is_not_text_is_refused() {
    assert_eq!(
        say(&sh(5000), "printf '\\377\\376'"),
        Err(RunnerError::Failed)
    );
}

#[test]
fn what_a_command_says_on_its_error_output_is_dropped() {
    let exec = sh(5000);
    assert_eq!(
        say(&exec, "echo secret >&2; echo out"),
        Ok((true, "out\n".into()))
    );
}

#[test]
fn exactly_the_cap_is_allowed_and_one_byte_more_is_not() {
    let exec = sh(20_000);
    let line = "printf '%01023d\\n' 0";
    let exact = format!("i=0; while [ $i -lt 1024 ]; do {line}; i=$((i+1)); done");
    let out = say(&exec, &exact).unwrap();
    assert_eq!((out.0, out.1.len()), (true, 1 << 20));
    assert_eq!(
        say(&exec, &format!("{exact}; printf x")),
        Err(RunnerError::Failed)
    );
}

#[test]
fn a_program_that_is_busy_for_a_moment_is_tried_again_and_one_that_stays_busy_is_not_waited_for_ever()
 {
    use std::fs::{self, File, OpenOptions};
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let dir = sysdeck_testutil::TempDir::new("busy");
    let script = dir.path().join("tool");
    fs::write(&script, "#!/bin/sh\necho ready\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let exec = Exec::new(&ToolDirs::one(dir.path()), Duration::from_secs(5));
    // Open for writing, `exec` of it is refused (ETXTBSY) until it is closed.
    let writer: File = OpenOptions::new().append(true).open(&script).unwrap();
    let closer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        drop(writer);
    });
    let out = exec.run("tool", &[]).unwrap();
    assert_eq!(out.stdout, "ready\n");
    closer.join().unwrap();
    let mut stuck = OpenOptions::new().append(true).open(&script).unwrap();
    stuck.write_all(b"# more\n").unwrap();
    let started = Instant::now();
    assert!(exec.run("tool", &[]).is_err());
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the wait for a busy program is bounded"
    );
    drop(stuck);
}

#[test]
fn a_program_that_is_not_there_is_an_error_at_once_and_is_not_tried_again() {
    let started = Instant::now();
    assert!(sh(5000).run("no-such-program", &[]).is_err());
    assert!(started.elapsed() < Duration::from_millis(200));
}

#[test]
fn a_program_is_taken_from_the_first_folder_that_has_it_and_the_path_is_the_list() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    let (first, second) = (
        sysdeck_testutil::TempDir::new("lvm-exec-1st"),
        sysdeck_testutil::TempDir::new("lvm-exec-2nd"),
    );
    for (dir, name, body) in [
        (&first, "lvs", "echo first-lvs"),
        (&second, "lvs", "echo second-lvs"),
        (&second, "mount", "echo \"$PATH\""),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let list = format!("{}:{}", first.path().display(), second.path().display());
    let exec = Exec::new(&ToolDirs::parse(&list).unwrap(), Duration::from_secs(5));
    assert_eq!(exec.run("lvs", &[]).unwrap().stdout, "first-lvs\n");
    assert_eq!(exec.run("mount", &[]).unwrap().stdout, format!("{list}\n"));
}
