use std::io::ErrorKind;
use std::os::fd::AsRawFd;

use super::*;

fn refused(path: &str) -> bool {
    checked(Path::new(path)).is_err_and(|error| error.kind() == ErrorKind::InvalidInput)
}

#[test]
fn a_device_is_a_file_of_dev_and_nothing_else() {
    assert_eq!(
        checked(Path::new("/dev/dri/card0")).unwrap(),
        "/dev/dri/card0"
    );
    assert_eq!(
        checked(Path::new("/dev/input/event7")).unwrap(),
        "/dev/input/event7"
    );
    for path in [
        "",
        "dev/dri/card0",
        "/",
        "/dev",
        "/tmp/card0",
        "/devices/card0",
        "/dev/../etc/passwd",
        "/dev/dri/../../etc/passwd",
        "/etc/dev/card0",
        "dri/card0",
    ] {
        assert!(refused(path), "{path:?}");
    }
}

#[test]
fn a_path_with_a_zero_or_that_is_not_text_is_refused_and_not_a_panic() {
    use std::os::unix::ffi::OsStrExt;
    assert!(refused("/dev/dri/card\0"));
    let not_text = Path::new(std::ffi::OsStr::from_bytes(b"/dev/dri/card\xff"));
    assert!(checked(not_text).is_err_and(|error| error.kind() == ErrorKind::InvalidInput));
}

#[test]
fn an_error_of_the_system_keeps_its_number() {
    assert_eq!(io_error(13).raw_os_error(), Some(13));
    assert_eq!(io_error(2).kind(), ErrorKind::NotFound);
}

/// A seat that says what it is told, one answer at each look, and sleeps a little when it is waited on.
struct Told {
    looks: Vec<Vec<Change>>,
    waits: Vec<Duration>,
    failing: bool,
}

impl Source for Told {
    fn take(&mut self) -> io::Result<Vec<Change>> {
        if self.looks.is_empty() {
            Ok(Vec::new())
        } else {
            Ok(self.looks.remove(0))
        }
    }

    fn wait(&mut self, left: Duration) -> io::Result<()> {
        self.waits.push(left);
        if self.failing {
            return Err(io::Error::other("the seat is gone"));
        }
        std::thread::sleep(left.min(Duration::from_millis(10)));
        Ok(())
    }
}

fn told(looks: Vec<Vec<Change>>) -> Told {
    Told {
        looks,
        waits: Vec::new(),
        failing: false,
    }
}

#[test]
fn a_seat_that_has_the_console_at_once_is_not_waited_for() {
    let mut seat = told(vec![vec![Change::Enabled]]);
    wait_enabled(&mut seat, Duration::from_secs(5)).unwrap();
    assert!(seat.waits.is_empty());
}

#[test]
fn a_seat_that_says_it_later_is_waited_for_until_it_does() {
    let mut seat = told(vec![
        vec![],
        vec![Change::Disabled],
        vec![],
        vec![Change::Enabled],
    ]);
    wait_enabled(&mut seat, Duration::from_secs(5)).unwrap();
    assert_eq!(
        seat.waits.len(),
        3,
        "once for each look that said nothing of Enabled"
    );
}

#[test]
fn a_seat_that_never_gives_the_console_is_an_error_after_the_limit_and_not_before() {
    let mut seat = told(vec![]);
    let started = Instant::now();
    let error = wait_enabled(&mut seat, Duration::from_millis(60)).unwrap_err();
    let waited = started.elapsed();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    assert!(waited >= Duration::from_millis(60), "{waited:?}");
    assert!(waited < Duration::from_secs(3), "{waited:?}");
    assert!(
        seat.waits
            .iter()
            .all(|left| *left <= Duration::from_millis(60))
    );
}

#[test]
fn with_no_time_the_seat_is_asked_once_and_not_waited_for() {
    let mut seat = told(vec![vec![Change::Disabled]]);
    let error = wait_enabled(&mut seat, Duration::ZERO).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    assert!(seat.waits.is_empty());
    let mut seat = told(vec![vec![Change::Enabled]]);
    wait_enabled(&mut seat, Duration::ZERO).unwrap();
}

#[test]
fn a_limit_too_long_to_add_is_no_limit_and_a_seat_that_fails_ends_the_wait() {
    let mut seat = told(vec![vec![]]);
    let error = wait_enabled(&mut seat, Duration::MAX).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::TimedOut);
    let mut seat = told(vec![]);
    seat.failing = true;
    let error = wait_enabled(&mut seat, Duration::from_secs(5)).unwrap_err();
    assert_eq!(error.to_string(), "the seat is gone");
    assert_eq!(seat.waits.len(), 1);
}

#[test]
fn a_console_is_one_of_the_twelve_function_keys() {
    assert_eq!(console_number(1).unwrap(), 1);
    assert_eq!(console_number(12).unwrap(), 12);
    for console in [0, 13, 99, u32::MAX] {
        let error = console_number(console).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput, "{console}");
    }
}

const INNER: &str = "SYSDECK_KIOSK_INNER_TEST";
const THE_REAL_SEAT: &str =
    "session::tests::the_real_seat_that_does_nothing_gives_the_console_and_is_waited_on";

/// The seat that libseat has for tests (`LIBSEAT_BACKEND=noop`), which needs the variable set before
/// the seat is opened. The program may not set it (`unsafe`), so the test runs itself again with it.
#[test]
fn the_real_seat_that_does_nothing_gives_the_console_and_is_waited_on() {
    if std::env::var_os(INNER).is_none() {
        let this = std::env::current_exe().unwrap();
        let out = std::process::Command::new(this)
            .args(["--exact", THE_REAL_SEAT, "--nocapture"])
            .env(INNER, "1")
            .env("LIBSEAT_BACKEND", "noop")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}");
        assert!(
            said.contains("1 passed"),
            "the test inside did not run: {said}"
        );
        return;
    }
    let mut session = Session::open().unwrap();
    session.wait_enabled(Duration::from_secs(2)).unwrap();
    // What the wait took is not said again.
    assert_eq!(session.dispatch().unwrap(), []);
    // Waiting on a seat that has nothing to say lasts what it was asked to.
    let started = Instant::now();
    Source::wait(&mut session, Duration::from_millis(80)).unwrap();
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(60), "{waited:?}");
    assert!(waited < Duration::from_secs(3), "{waited:?}");
    let device = session.open_device(Path::new("/dev/null")).unwrap();
    assert!(device.as_fd().as_raw_fd() >= 0);
    // It does not go to the program that the kiosk starts.
    let flags = rustix::io::fcntl_getfd(device.as_fd()).unwrap();
    assert!(flags.contains(rustix::io::FdFlags::CLOEXEC));
    // A copy for each scanout is another descriptor of the same file, closed on `exec` too.
    let copy = device.duplicate().unwrap();
    assert_ne!(copy.as_fd().as_raw_fd(), device.as_fd().as_raw_fd());
    let flags = rustix::io::fcntl_getfd(copy.as_fd()).unwrap();
    assert!(flags.contains(rustix::io::FdFlags::CLOEXEC));
    let (one, other) = (
        rustix::fs::fstat(device.as_fd()).unwrap(),
        rustix::fs::fstat(copy.as_fd()).unwrap(),
    );
    assert_eq!((one.st_dev, one.st_ino), (other.st_dev, other.st_ino));
    // What was opened is handed back, once; and a console that is not a key is not asked for.
    assert_eq!(session.records.len(), 1);
    session.release_devices().unwrap();
    assert!(session.records.is_empty());
    session.release_devices().unwrap();
    let error = session.switch_to(13).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    // The descriptor is the kiosk's own: it is good after the seat is let go.
    drop(session);
    let stat = rustix::fs::fstat(device.as_fd()).unwrap();
    assert_eq!(
        rustix::fs::FileType::from_raw_mode(stat.st_mode),
        rustix::fs::FileType::CharacterDevice
    );
    let mut session = Session::open().unwrap();
    session.wait_enabled(Duration::from_secs(2)).unwrap();
    // A device handed back leaves no descriptor behind: neither the kiosk's nor the seat's (audit of
    // 2026-12-30, S-04: the seat's stayed open, one for every device at every change of console).
    let before = crate::fds::open().unwrap();
    for _ in 0..5 {
        drop(session.open_device(Path::new("/dev/null")).unwrap());
        session.release_devices().unwrap();
    }
    assert_eq!(crate::fds::open().unwrap(), before);
}
