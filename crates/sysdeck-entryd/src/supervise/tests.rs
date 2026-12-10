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
    assert!(journal.starts_with("too many conversations: waiting "));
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

    let mut host = Fake::default();
    let journal = handle_one(&mut host, &mut limit(), me());
    assert!(journal.contains("the worker could not be run: no worker"));
    assert_eq!(host.log, ["worker"]);
}
