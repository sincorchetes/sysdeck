//! A fake cupsd for the tests: a unix socket in a private folder of the temporary directory
//! that answers each request, in order, with a canned IPP message. The folder is removed when
//! the fake is dropped, also when a test fails. Dev-only: it is `cfg(test)`, not a dependency.

use std::{
    fs,
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use sysdeck_ipp::{
    Client,
    wire::{self, Attribute, Group, GroupKind, Message, StringKind, Value},
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The status and the groups of one answer.
pub struct Answer(pub u16, pub Vec<Group>);

pub fn ok(groups: Vec<Group>) -> Answer {
    Answer(0, groups)
}

pub struct Fake {
    dir: PathBuf,
    path: PathBuf,
    thread: Option<JoinHandle<Vec<u16>>>,
    /// The requests it read, kept as they were decoded.
    seen: Arc<Mutex<Vec<Message>>>,
}

pub fn serve(answers: Vec<Answer>) -> Fake {
    let dir = std::env::temp_dir().join(format!(
        "sysdeck-printing-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("cups.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&seen);
    let thread = thread::spawn(move || {
        answers
            .into_iter()
            .map_while(|a| one(&listener, a, &kept))
            .collect()
    });
    Fake {
        dir,
        path,
        thread: Some(thread),
        seen,
    }
}

impl Fake {
    pub fn client(&self) -> Client {
        Client::at(&self.path)
            .with_timeout(Duration::from_secs(5))
            .acting_as("alice")
    }

    /// The value of an attribute of the operation group of the first request it read.
    pub fn first_request_value(&self, name: &str) -> Option<Value> {
        let seen = self.seen.lock().unwrap();
        seen.first()?
            .groups
            .first()?
            .attribute(name)?
            .first()
            .cloned()
    }

    /// The operation codes of the requests it read, in order. Call it after the calls are made.
    pub fn operations(mut self) -> Vec<u16> {
        // A fake that still waits for a request is unblocked by a connection that says nothing.
        let _ = UnixStream::connect(&self.path);
        self.thread.take().unwrap().join().unwrap()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = UnixStream::connect(&self.path);
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Serves one connection: the operation code it asked for, or `None` if it was not a request.
fn one(listener: &UnixListener, answer: Answer, seen: &Mutex<Vec<Message>>) -> Option<u16> {
    let (mut stream, _) = listener.accept().ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut head = Vec::new();
    let mut byte = [0u8];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).ok()?;
        head.push(byte[0]);
    }
    let length: usize = String::from_utf8(head)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("Content-Length: "))?
        .parse()
        .ok()?;
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).ok()?;
    let request = wire::decode(&body).ok()?;
    seen.lock().unwrap().push(request.clone());
    let Answer(status, groups) = answer;
    let reply = Message {
        version: (1, 1),
        code: status,
        request_id: request.request_id,
        groups: [vec![operation_group()], groups].concat(),
        data: Vec::new(),
    };
    let body = wire::encode(&reply).ok()?;
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(&body).ok()?;
    Some(request.code)
}

fn operation_group() -> Group {
    Group::new(
        GroupKind::Operation,
        vec![
            Attribute::string("attributes-charset", StringKind::Charset, "utf-8"),
            Attribute::string(
                "attributes-natural-language",
                StringKind::NaturalLanguage,
                "en",
            ),
        ],
    )
}

pub fn printer_group(name: &str) -> Group {
    Group::new(
        GroupKind::Printer,
        vec![
            Attribute::string("printer-name", StringKind::Name, name),
            Attribute::single("printer-state", Value::Enum(3)),
            Attribute::boolean("printer-is-accepting-jobs", true),
        ],
    )
}

pub fn job_group(id: i32, state: i32, uuid: &str) -> Group {
    Group::new(
        GroupKind::Job,
        vec![
            Attribute::integer("job-id", id),
            Attribute::string("job-name", StringKind::Name, "report.pdf"),
            Attribute::string("job-originating-user-name", StringKind::Name, "alice"),
            Attribute::string("job-uuid", StringKind::Uri, uuid),
            Attribute::single("job-state", Value::Enum(state)),
            Attribute::string(
                "job-printer-uri",
                StringKind::Uri,
                "ipp://localhost/printers/hp",
            ),
        ],
    )
}
