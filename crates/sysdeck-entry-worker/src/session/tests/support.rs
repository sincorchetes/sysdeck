//! A PAM, a database of users, a launcher and a greeter that write down what is done to them.

use std::{
    cell::RefCell,
    io::{self, Cursor, Read, Write},
    os::unix::process::ExitStatusExt,
    process::ExitStatus,
    rc::Rc,
};

use sysdeck_entry::{
    catalog::Session,
    protocol::{Event, Request},
};
use sysdeck_pam::{
    Conversation, EnvName, EnvValue, EnvVar, Failure, Secret, Step, Style, TtyName, UserName,
};

use crate::{
    Account, Accounts, AuthorizedLogin, Environment, HandOver, Launcher, OpenLogin, Ready, Seat,
    SessionError, greeter::Greeter, run_session,
};

type Log = Rc<RefCell<Vec<String>>>;

/// How the machine of a test behaves.
pub struct Machine {
    pub uid: u32,
    /// The step that fails: `open`, `run` or `close`.
    pub fails: Option<&'static str>,
    pub says_on_open: Option<(Style, &'static str)>,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            uid: 1000,
            fails: None,
            says_on_open: None,
        }
    }
}

/// Whether the greeter keeps its side of the connection open after what it says.
pub enum Stays {
    No,
    Yes,
}

pub struct Link {
    says: Cursor<Vec<u8>>,
    stays: bool,
    heard: Rc<RefCell<Vec<u8>>>,
}

impl Read for Link {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.says.read(buffer)? {
            // As a socket with a time out answers when the other side says nothing.
            0 if self.stays => Err(io::ErrorKind::WouldBlock.into()),
            read => Ok(read),
        }
    }
}

impl Write for Link {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.heard.borrow_mut().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Login {
    log: Log,
    fails: Option<&'static str>,
    says_on_open: Option<(Style, &'static str)>,
    /// What PAM keeps of the conversation: the greeter.
    conversation: Greeter<Link>,
    closed: bool,
}

fn step(log: &Log, fails: Option<&str>, name: &str) -> Result<(), Failure> {
    log.borrow_mut().push(name.to_owned());
    // 14 is SESSION_ERR.
    Failure::check(Step::Session, if fails == Some(name) { 14 } else { 0 })
}

impl AuthorizedLogin for Login {
    type Open = Self;

    fn user(&self) -> Result<UserName, Failure> {
        Ok(UserName::new("ana").unwrap())
    }

    fn set_env(&mut self, name: &EnvName, value: &EnvValue) -> Result<(), Failure> {
        let line = format!("env {}={}", name.as_str(), value.as_str());
        self.log.borrow_mut().push(line);
        Ok(())
    }

    fn set_tty(&mut self, tty: &TtyName) -> Result<(), Failure> {
        let line = format!("tty {}", tty.as_str());
        self.log.borrow_mut().push(line);
        Ok(())
    }

    fn open(mut self) -> Result<Self, Failure> {
        if let Some((style, text)) = self.says_on_open {
            self.conversation.ask(style, text.as_bytes());
        }
        step(&self.log, self.fails, "open")?;
        Ok(self)
    }
}

impl OpenLogin for Login {
    fn env(&self) -> Result<Vec<EnvVar>, Failure> {
        Ok(vec![])
    }

    fn close(mut self) -> Result<(), Failure> {
        self.closed = true;
        step(&self.log, self.fails, "close")
    }
}

/// As the guard of the binding: what is dropped without being closed is undone then.
impl Drop for Login {
    fn drop(&mut self) {
        if !self.closed {
            self.log.borrow_mut().push("drop".to_owned());
        }
    }
}

struct Users(u32);

impl Accounts for Users {
    fn find(&self, _: &str) -> io::Result<Option<Account>> {
        Ok(Some(Account {
            uid: self.0,
            home: "/home/ana".into(),
            shell: "/bin/sh".into(),
        }))
    }
}

struct Runs {
    log: Log,
    fails: Option<&'static str>,
}

impl Launcher for Runs {
    fn run(
        &mut self,
        user: &UserName,
        command: &[String],
        _: &Environment,
    ) -> io::Result<ExitStatus> {
        let line = format!("run {} {}", user.as_str(), command.join(" "));
        self.log.borrow_mut().push(line);
        if self.fails == Some("run") {
            return Err(io::Error::other("no helper"));
        }
        Ok(ExitStatus::from_raw(0))
    }
}

pub struct Done {
    pub result: Result<ExitStatus, SessionError>,
    pub log: Vec<String>,
    pub sent: Vec<Event>,
}

/// Hands over by writing down that it did, and how long the password was, and never what it was.
pub struct Gives {
    pub log: Log,
    pub fails: bool,
}

impl HandOver for Gives {
    fn give(&mut self, user: &UserName, _: &Environment, password: Secret) -> io::Result<()> {
        let line = format!("give {} {}", user.as_str(), password.len());
        self.log.borrow_mut().push(line);
        if self.fails {
            return Err(io::Error::other("no helper"));
        }
        Ok(())
    }
}

pub fn run(machine: Machine, greeter_says: &[Request], stays: Stays) -> Done {
    run_keeping(machine, greeter_says, stays, None, false)
}

/// The same, with the password of the login that the dialogue kept (if any) and a way to hand it
/// over (whose handing fails if `give_fails`) when there is a password and `keyring` says so.
pub fn run_keeping(
    machine: Machine,
    greeter_says: &[Request],
    stays: Stays,
    password: Option<&[u8]>,
    give_fails: bool,
) -> Done {
    run_with(machine, greeter_says, stays, password, Some(give_fails))
}

/// Without a way to hand it over at all, as when the administrator did not turn it on.
pub fn run_without_keyring(
    machine: Machine,
    greeter_says: &[Request],
    stays: Stays,
    password: Option<&[u8]>,
) -> Done {
    run_with(machine, greeter_says, stays, password, None)
}

fn run_with(
    machine: Machine,
    greeter_says: &[Request],
    stays: Stays,
    password: Option<&[u8]>,
    keyring: Option<bool>,
) -> Done {
    let mut says = Vec::new();
    for request in greeter_says {
        request.write(&mut says).unwrap();
    }
    let heard = Rc::new(RefCell::new(Vec::new()));
    let greeter = Greeter::new(Link {
        says: Cursor::new(says),
        stays: matches!(stays, Stays::Yes),
        heard: Rc::clone(&heard),
    });
    let log = Log::default();
    let ready = Ready {
        login: Login {
            log: Rc::clone(&log),
            fails: machine.fails,
            says_on_open: machine.says_on_open,
            conversation: greeter.clone(),
            closed: false,
        },
        session: Session {
            id: "sway".into(),
            name: "Sway".into(),
            command: vec!["sway".into()],
            desktops: vec![],
        },
        greeter,
        password: password.map(|bytes| Secret::from_bytes(bytes).unwrap()),
    };
    let seat = Seat {
        name: "seat0".into(),
        vt: 2,
    };
    let mut launcher = Runs {
        log: Rc::clone(&log),
        fails: machine.fails,
    };
    let mut gives = keyring.map(|fails| Gives {
        log: Rc::clone(&log),
        fails,
    });
    let keyring = gives.as_mut().map(|gives| gives as &mut dyn HandOver);
    let result = run_session(ready, &seat, &Users(machine.uid), &mut launcher, keyring);
    let heard = heard.borrow();
    let mut rest = heard.as_slice();
    let mut sent = vec![];
    while !rest.is_empty() {
        sent.push(Event::read(&mut rest).unwrap());
    }
    let log = log.borrow().clone();
    Done { result, log, sent }
}
