//! A greeter that says what the test scripted, and a PAM that does what the test scripted.

use std::{
    cell::RefCell,
    collections::VecDeque,
    fs,
    io::{self, Cursor, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
};

use sysdeck_entry::{
    catalog::{Catalog, Trust},
    protocol::{Event, ProtocolError, Request, VERSION},
};
use sysdeck_pam::{AccountFailure, Conversation, Failure, Reply, Secret, Step, Style, UserName};

use crate::{Pam, Ready, Refusal, serve};

/// What the manager wrote.
type Written = Rc<RefCell<Vec<u8>>>;

pub struct Link {
    greeter: Cursor<Vec<u8>>,
    manager: Written,
}

impl Read for Link {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.greeter.read(buffer)
    }
}

impl Write for Link {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.manager.borrow_mut().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// One attempt: what PAM asks, and how it ends whatever it is answered.
pub struct Attempt {
    pub asks: Vec<(Style, &'static str)>,
    pub result: Result<(), Refusal>,
}

pub fn yes(asks: &[(Style, &'static str)]) -> Attempt {
    Attempt {
        asks: asks.to_vec(),
        result: Ok(()),
    }
}

pub fn no(code: i32) -> Attempt {
    let failure = Failure::check(Step::Authenticate, code).unwrap_err();
    Attempt {
        asks: vec![],
        result: Err(Refusal::Authentication(failure)),
    }
}

pub fn no_account(code: i32) -> Attempt {
    let failure = AccountFailure::check(code).unwrap_err();
    Attempt {
        asks: vec![],
        result: Err(Refusal::Account(failure)),
    }
}

#[derive(Default)]
pub struct FakePam {
    attempts: VecDeque<Attempt>,
    pub users: Vec<String>,
    /// What PAM was handed back for each message: the bytes of an answer.
    pub heard: Vec<String>,
}

impl Pam for FakePam {
    type Login = String;

    fn authorize(
        &mut self,
        user: &UserName,
        mut conversation: Box<dyn Conversation>,
    ) -> Result<String, Refusal> {
        self.users.push(user.as_str().to_owned());
        let attempt = self.attempts.pop_front().expect("an attempt not scripted");
        for (style, text) in attempt.asks {
            self.heard
                .push(match conversation.ask(style, text.as_bytes()) {
                    Reply::Nothing => "nothing".to_owned(),
                    Reply::Cancel => "cancel".to_owned(),
                    Reply::Answer(secret) => {
                        format!("answer {}", String::from_utf8_lossy(secret.as_bytes()))
                    }
                });
        }
        attempt.result.map(|()| user.as_str().to_owned())
    }
}

pub fn hello() -> Request {
    Request::Hello { version: VERSION }
}

pub fn begin(user: &str) -> Request {
    Request::Begin {
        user: user.to_owned(),
    }
}

pub fn answer(text: &str) -> Request {
    Request::Answer(Some(Secret::from_bytes(text.as_bytes()).unwrap()))
}

pub fn start(session: &str) -> Request {
    Request::Start {
        session: session.to_owned(),
    }
}

/// A catalog with the session `sway`, from a folder of the user running the test.
fn catalog() -> Catalog {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "sysdeck-worker-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    let file = dir.join("sway.desktop");
    fs::write(&file, "[Desktop Entry]\nName=Sway\nExec=/bin/sh\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    let trust = Trust::new(fs::metadata(&dir).unwrap().uid(), &dir);
    let catalog = Catalog::load(std::slice::from_ref(&dir), "en", &trust);
    fs::remove_dir_all(&dir).unwrap();
    catalog
}

pub struct Run {
    pub result: Result<Option<Ready<String, Link>>, ProtocolError>,
    pub sent: Vec<Event>,
    pub pam: FakePam,
}

impl Run {
    /// The user and the session of a conversation that ended well.
    pub fn ready(&self) -> Option<(&str, &str)> {
        let ready = self.result.as_ref().ok()?.as_ref()?;
        Some((&ready.login, &ready.session.id))
    }
}

/// Serves a greeter that says `requests`, in order, and then hangs up.
pub fn run(requests: &[Request], attempts: Vec<Attempt>) -> Run {
    run_keeping(requests, attempts, false)
}

/// The same, with the password of the user who gets in kept, or not.
pub fn run_keeping(requests: &[Request], attempts: Vec<Attempt>, keep_password: bool) -> Run {
    let mut greeter = Vec::new();
    for request in requests {
        request.write(&mut greeter).unwrap();
    }
    let manager = Written::default();
    let link = Link {
        greeter: Cursor::new(greeter),
        manager: Rc::clone(&manager),
    };
    let mut pam = FakePam {
        attempts: attempts.into(),
        ..FakePam::default()
    };
    let result = serve(link, &mut pam, &catalog(), keep_password);
    let written = manager.borrow();
    let mut rest = written.as_slice();
    let mut sent = vec![];
    while !rest.is_empty() {
        sent.push(Event::read(&mut rest).unwrap());
    }
    Run { result, sent, pam }
}
