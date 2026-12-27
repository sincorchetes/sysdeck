use std::{
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

use super::*;

/// A folder with a script in the place of the worker and of `systemctl`.
struct Fakes(PathBuf);

impl Fakes {
    fn new(script: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-entryd-host-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("program");
        let script = format!(
            "#!/bin/sh\nPATH=/run/current-system/sw/bin:/usr/bin:/bin\ncd {}\n{script}\n",
            dir.display()
        );
        let source = dir.join("source");
        fs::write(&source, script).unwrap();
        fs::set_permissions(&source, fs::Permissions::from_mode(0o755)).unwrap();
        // Copied by another process: a thread of this one that forks while the program is open
        // for writing would make running it fail ("Text file busy").
        let copied = Command::new("cp").args([&source, &path]).status().unwrap();
        assert!(copied.success());
        Self(dir)
    }

    fn host(&self) -> SystemHost {
        SystemHost {
            worker: self.0.join("program"),
            systemctl: self.0.join("program"),
            seat: "seat0".into(),
            vt: 1,
            lang: "es_ES.UTF-8".into(),
            data_dirs: None,
            lock: "/run/sysdeck/seat0.lock".into(),
        }
    }
}

impl Drop for Fakes {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_worker_gets_the_seat_the_connection_as_its_input_and_only_what_is_named() {
    let fakes = Fakes::new(
        "printf '%s ' \"$@\" \"$LANG\" \"$SYSDECK_SEAT_LOCK\" \"${HOME-unset}\" \"${XDG_DATA_DIRS-unset}\" > got\n\
         echo hello >&0\nexit 4",
    );
    let (connection, mut greeter) = UnixStream::pair().unwrap();

    let status = fakes.host().serve(connection).unwrap();

    assert_eq!(status.code(), Some(4));
    assert_eq!(
        fs::read_to_string(fakes.0.join("got")).unwrap(),
        "seat0 1 es_ES.UTF-8 /run/sysdeck/seat0.lock unset unset "
    );
    let mut said = String::new();
    greeter.read_to_string(&mut said).unwrap();
    assert_eq!(said, "hello\n");
}

#[test]
fn the_worker_is_told_where_the_sessions_are_when_the_unit_says() {
    let fakes = Fakes::new("printf '%s' \"$XDG_DATA_DIRS\" > got");
    let (connection, _greeter) = UnixStream::pair().unwrap();
    let mut host = fakes.host();
    host.data_dirs = Some("/nix/store/x-desktops/share".into());

    host.serve(connection).unwrap();

    assert_eq!(
        fs::read_to_string(fakes.0.join("got")).unwrap(),
        "/nix/store/x-desktops/share"
    );
}

#[test]
fn the_greeter_is_started_through_systemctl_without_waiting_for_it() {
    let fakes = Fakes::new("printf '%s ' \"$@\" > got");
    fakes.host().start_greeter().unwrap();
    assert_eq!(
        fs::read_to_string(fakes.0.join("got")).unwrap(),
        "--no-block start sysdeck-greeter.service "
    );

    let failing = Fakes::new("exit 1");
    assert!(failing.host().start_greeter().is_err());
}

#[test]
fn the_greeter_is_running_if_systemd_says_so_or_cannot_be_asked() {
    let active = Fakes::new("printf '%s ' \"$@\" > got");
    assert!(active.host().greeter_running());
    assert_eq!(
        fs::read_to_string(active.0.join("got")).unwrap(),
        "--quiet is-active sysdeck-greeter.service "
    );
    assert!(!Fakes::new("exit 3").host().greeter_running());

    let mut lost = active.host();
    lost.systemctl = active.0.join("missing");
    assert!(lost.greeter_running());
}

#[test]
fn systemctl_is_run_by_its_full_path_and_with_no_environment_of_ours() {
    assert!(Path::new(SYSTEMCTL).is_absolute());
    // `HOME` is set for every test; the fake says whether it was given it.
    assert!(std::env::var_os("HOME").is_some());
    let started = Fakes::new("printf '%s' \"${HOME-unset}\" > got");
    started.host().start_greeter().unwrap();
    assert_eq!(fs::read_to_string(started.0.join("got")).unwrap(), "unset");
    let asked = Fakes::new("printf '%s' \"${HOME-unset}\" > got");
    assert!(asked.host().greeter_running());
    assert_eq!(fs::read_to_string(asked.0.join("got")).unwrap(), "unset");
}

#[test]
fn the_console_is_the_getty_of_the_same_terminal() {
    let fakes = Fakes::new("printf '%s ' \"$@\" > got");

    fakes.host().console().unwrap();

    assert_eq!(
        fs::read_to_string(fakes.0.join("got")).unwrap(),
        "--no-block start getty@tty1.service "
    );
}

#[test]
fn a_pause_lasts_what_it_is_asked_to() {
    let wait = Duration::from_millis(20);
    let before = Instant::now();

    Fakes::new("").host().pause(wait);

    assert!(before.elapsed() >= wait);
}
