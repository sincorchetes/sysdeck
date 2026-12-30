use std::os::unix::process::ExitStatusExt;

use super::*;

#[derive(Default)]
struct Fake {
    log: Vec<String>,
    worker: Option<i32>,
}

impl Host for Fake {
    fn start_greeter(&mut self) -> io::Result<()> {
        unreachable!("only the watch starts the greeter")
    }

    fn greeter_running(&mut self) -> bool {
        unreachable!("handling a connection does not look")
    }

    fn console(&mut self) -> io::Result<()> {
        unreachable!("handling a connection does not give up")
    }

    fn serve(&mut self, _: UnixStream) -> io::Result<ExitStatus> {
        self.log.push("worker".into());
        match self.worker {
            Some(status) => Ok(ExitStatus::from_raw(status)),
            None => Err(io::Error::other("no worker")),
        }
    }

    fn pause(&mut self, wait: Duration) {
        self.log.push(format!("pause {}", wait.as_secs()));
    }
}

/// The user running the test, who is who connects here.
fn me() -> u32 {
    let (one, _other) = UnixStream::pair().unwrap();
    peer_uid(&one).unwrap()
}

fn handle_one(host: &mut Fake, limit: &mut Limit, greeter: u32) -> String {
    let (connection, _greeter) = UnixStream::pair().unwrap();
    let mut journal = Vec::new();
    handle(host, limit, greeter, connection, &mut journal);
    String::from_utf8(journal).unwrap()
}

fn limit() -> Limit {
    Limit::new(10, Duration::from_secs(60))
}

#[test]
fn a_connection_of_the_greeter_gets_a_worker() {
    let mut host = Fake {
        worker: Some(0),
        ..Fake::default()
    };

    let journal = handle_one(&mut host, &mut limit(), me());

    assert_eq!(host.log, ["worker"]);
    assert_eq!(journal, "");
}

#[test]
fn anyone_else_is_hung_up_on() {
    let mut host = Fake::default();

    let journal = handle_one(&mut host, &mut limit(), me() + 1);

    assert!(host.log.is_empty());
    assert_eq!(
        journal,
        format!("refused a connection of the user {}\n", me())
    );
}

#[test]
fn past_the_limit_the_worker_waits() {
    let mut host = Fake {
        worker: Some(0),
        ..Fake::default()
    };
    let mut limit = Limit::new(1, Duration::from_secs(60));

    handle_one(&mut host, &mut limit, me());
    let journal = handle_one(&mut host, &mut limit, me());

    assert!(host.log[1].starts_with("pause "), "{:?}", host.log);
    assert!(journal.starts_with(
        "too many conversations, or too many that ended with nobody logged in: waiting "
    ));
}

#[test]
fn conversations_that_end_with_nobody_logged_in_make_the_next_one_wait_and_a_login_forgets_none() {
    // 0x300 is an exit with code 3, which is what the worker says then.
    let mut host = Fake {
        worker: Some(0x300),
        ..Fake::default()
    };
    let mut limit = limit();
    let said: Vec<String> = (0..4)
        .map(|_| handle_one(&mut host, &mut limit, me()))
        .collect();
    // Not a failure of the worker: nothing is written for it. The fourth one waited.
    assert_eq!(said[..3], ["", "", ""]);
    // The wait is counted from when the third ended, a moment ago: what is left of five seconds
    // is said rounded up.
    assert!(said[3].ends_with("waiting 5 s\n"), "{said:?}");
    assert_eq!(
        host.log
            .iter()
            .filter(|line| line.starts_with("pause"))
            .count(),
        1
    );

    // A login that worked wipes nothing of the wait (finding A-37): the next one waits too.
    host.worker = Some(0);
    handle_one(&mut host, &mut limit, me());
    host.log.clear();
    assert!(handle_one(&mut host, &mut limit, me()).contains("waiting"));
    assert!(
        host.log
            .first()
            .is_some_and(|line| line.starts_with("pause")),
        "{:?}",
        host.log
    );
}

#[test]
fn a_worker_that_fails_or_cannot_be_run_counts_as_nobody_logged_in() {
    for worker in [Some(0x100), None] {
        let mut host = Fake {
            worker,
            ..Fake::default()
        };
        let mut limit = limit();
        for _ in 0..3 {
            handle_one(&mut host, &mut limit, me());
        }
        host.log.clear();
        handle_one(&mut host, &mut limit, me());
        assert!(
            host.log[0].starts_with("pause "),
            "{worker:?}: {:?}",
            host.log
        );
    }
}

#[test]
fn a_connection_that_is_hung_up_on_does_not_count() {
    let mut host = Fake {
        worker: Some(0),
        ..Fake::default()
    };
    let mut limit = Limit::new(1, Duration::from_secs(60));
    for _ in 0..5 {
        handle_one(&mut host, &mut limit, me() + 1);
    }
    assert_eq!(handle_one(&mut host, &mut limit, me()), "");
    assert_eq!(host.log, ["worker"]);
}

#[test]
fn a_worker_that_fails_is_written_down() {
    // 0x100 is an exit with code 1.
    let mut host = Fake {
        worker: Some(0x100),
        ..Fake::default()
    };
    let journal = handle_one(&mut host, &mut limit(), me());
    assert!(journal.contains("the worker ended with exit status: 1"));
    // What the worker says for nobody logged in is not written down as a failure of it.
    host.worker = Some(0x300);
    assert_eq!(handle_one(&mut host, &mut limit(), me()), "");

    let mut host = Fake::default();
    let journal = handle_one(&mut host, &mut limit(), me());
    assert!(journal.contains("the worker could not be run: no worker"));
    assert_eq!(host.log, ["worker"]);
}

/// How a conversation of the greeter, with a worker that ends with `status` (or cannot be run),
/// is said to have ended.
fn ended_with(status: Option<i32>) -> Option<Ended> {
    let mut host = Fake {
        worker: status,
        ..Fake::default()
    };
    let (connection, _greeter) = UnixStream::pair().unwrap();
    handle(&mut host, &mut limit(), me(), connection, &mut Vec::new())
}

#[test]
fn only_a_worker_that_ended_well_is_a_login_and_one_hung_up_on_is_no_conversation() {
    assert_eq!(ended_with(Some(0)), Some(Ended::LoggedIn));
    // The raw status of a process that exited with a code is the code times 256.
    assert_eq!(ended_with(Some(NOBODY_LOGGED_IN << 8)), Some(Ended::Nobody));
    assert_eq!(
        ended_with(Some(LOGGED_IN_THEN_FAILED << 8)),
        Some(Ended::LoggedInThenFailed)
    );
    assert_eq!(ended_with(Some(1 << 8)), Some(Ended::Nobody));
    assert_eq!(
        ended_with(Some(9)),
        Some(Ended::Nobody),
        "killed by a signal"
    );
    assert_eq!(ended_with(None), Some(Ended::Nobody));
    let mut host = Fake::default();
    let (connection, _greeter) = UnixStream::pair().unwrap();
    let hung_up = handle(
        &mut host,
        &mut limit(),
        me() + 1,
        connection,
        &mut Vec::new(),
    );
    assert_eq!(hung_up, None);
}
