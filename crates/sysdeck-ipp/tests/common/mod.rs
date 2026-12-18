//! A fake cupsd on a unix socket in a private folder of the temporary directory. The folder is
//! removed when the fake is dropped, also when the test fails.

#![allow(dead_code)]

use std::{
    fs,
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use sysdeck_ipp::{
    Client, JobId, PrinterName,
    wire::{self, Attribute, Group, GroupKind, Message, StringKind, Value},
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// What the fake does with one connection, after it has read the request.
pub enum Reply {
    /// An IPP answer with this status and these groups, and the id of the request.
    Ipp(u16, Vec<Group>),
    /// These bytes, exactly (an HTTP answer, well formed or not).
    Raw(Vec<u8>),
    /// These bytes, one at a time, with a pause after each.
    Drip(Vec<u8>, Duration),
    /// Read the request and say nothing for this long.
    Silent(Duration),
}

/// What the fake read from a connection.
pub struct Seen {
    pub head: String,
    pub message: Message,
}

pub struct Fake {
    dir: PathBuf,
    pub path: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Vec<Seen>>>,
}

pub fn serve(replies: Vec<Reply>) -> Fake {
    let dir = std::env::temp_dir().join(format!(
        "sysdeck-ipp-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("cups.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = thread::spawn(move || run(listener, replies, &flag));
    Fake {
        dir,
        path,
        stop,
        thread: Some(thread),
    }
}

impl Fake {
    pub fn client(&self) -> Client {
        Client::at(&self.path)
            .with_timeout(Duration::from_secs(5))
            .acting_as("alice")
    }

    /// Stops the fake and returns the requests it read.
    pub fn finish(mut self) -> Vec<Seen> {
        self.stop_and_join().unwrap_or_default()
    }

    fn stop_and_join(&mut self) -> Option<Vec<Seen>> {
        self.stop.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.path);
        self.thread.take()?.join().ok()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop_and_join();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn run(listener: UnixListener, replies: Vec<Reply>, stop: &AtomicBool) -> Vec<Seen> {
    let mut seen = Vec::new();
    for reply in replies {
        let Ok((mut stream, _)) = listener.accept() else {
            break;
        };
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Some(request) = read_request(&mut stream) else {
            continue;
        };
        let id = request.message.request_id;
        seen.push(request);
        answer(&mut stream, reply, id);
    }
    seen
}

fn read_request(stream: &mut UnixStream) -> Option<Seen> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut bytes = Vec::new();
    let mut byte = [0u8];
    while !bytes.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).ok()?;
        bytes.push(byte[0]);
    }
    let head = String::from_utf8(bytes).ok()?;
    let length: usize = head
        .lines()
        .find_map(|l| l.strip_prefix("Content-Length: "))?
        .parse()
        .ok()?;
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).ok()?;
    Some(Seen {
        head,
        message: wire::decode(&body).ok()?,
    })
}

fn answer(stream: &mut UnixStream, reply: Reply, request_id: u32) {
    match reply {
        Reply::Ipp(status, groups) => {
            let message = Message {
                version: (1, 1),
                code: status,
                request_id,
                groups,
                data: Vec::new(),
            };
            let _ = stream.write_all(&http_ok(&wire::encode(&message).unwrap()));
        }
        Reply::Raw(bytes) => {
            let _ = stream.write_all(&bytes);
        }
        Reply::Drip(bytes, pause) => {
            for byte in bytes {
                if stream.write_all(&[byte]).is_err() {
                    return;
                }
                thread::sleep(pause);
            }
        }
        Reply::Silent(wait) => thread::sleep(wait),
    }
}

pub fn http_ok(body: &[u8]) -> Vec<u8> {
    let mut bytes = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    bytes.extend(body);
    bytes
}

pub fn operation_group() -> Group {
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

pub fn job_group(id: i32, name: &str) -> Group {
    Group::new(
        GroupKind::Job,
        vec![
            Attribute::integer("job-id", id),
            Attribute::string("job-name", StringKind::Name, name),
            Attribute::single("job-state", Value::Enum(5)),
            Attribute::string(
                "job-printer-uri",
                StringKind::Uri,
                "ipp://localhost/printers/hp",
            ),
        ],
    )
}

/// The value of the first attribute of that name in the operation group of a request.
pub fn operation_value(seen: &Seen, name: &str) -> Option<Value> {
    seen.message.groups[0].attribute(name)?.first().cloned()
}

pub fn ok(groups: Vec<Group>) -> Reply {
    Reply::Ipp(0, [vec![operation_group()], groups].concat())
}

pub fn name(text: &str) -> PrinterName {
    PrinterName::new(text).unwrap()
}

pub fn id(n: i32) -> JobId {
    JobId::new(n).unwrap()
}

pub fn texts(value: Option<Value>) -> String {
    value
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub fn keywords(seen: &Seen, attribute: &str) -> Vec<String> {
    let found = seen.message.groups[0].attribute(attribute).unwrap();
    found
        .values
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}
