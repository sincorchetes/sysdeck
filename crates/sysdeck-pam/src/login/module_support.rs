//! The login against the PAM module of the tests, which the real `libpam` runs: what stock
//! modules cannot do without root. It asks for a password, says things, asks a visible question
//! and writes down each call and the cleanup of the handle with the status `pam_end` gave it.

use std::{cell::RefCell, ffi::CString, fs, path::PathBuf, rc::Rc};

use super::*;
use crate::{
    Reply, Secret, Style,
    testing::{Scratch, build_module},
};

pub(super) type Asked = Rc<RefCell<Vec<(Style, Vec<u8>)>>>;

/// Answers every question with `answer` (or cancels if there is none), says `Nothing` to every
/// message, and records what it was asked.
struct Answering {
    answer: Option<Vec<u8>>,
    asked: Asked,
}

impl Conversation for Answering {
    fn ask(&mut self, style: Style, text: &[u8]) -> Reply {
        self.asked.borrow_mut().push((style, text.to_vec()));
        match (&self.answer, style.asks()) {
            (_, false) => Reply::Nothing,
            (Some(bytes), true) => Reply::Answer(Secret::from_bytes(bytes).unwrap()),
            (None, true) => Reply::Cancel,
        }
    }
}

pub(super) struct Setup {
    scratch: Scratch,
    log: PathBuf,
    asked: Asked,
}

/// A service `t` that runs the module in every stack with these arguments.
pub(super) fn setup(arguments: &str) -> Setup {
    let scratch = Scratch::new("module");
    let module = build_module(&scratch);
    let log = scratch.root().join("log");
    let line = |stack: &str| {
        format!(
            "{stack} required {} {arguments} log={}\n",
            module.display(),
            log.display()
        )
    };
    let service = [line("auth"), line("account"), line("session")].concat();
    scratch.write("t", &service, 0o644);
    Setup {
        scratch,
        log,
        asked: Rc::default(),
    }
}

pub(super) fn login(s: &Setup, user: &str, answer: Option<&[u8]>) -> Login<Fresh> {
    let confdir = CString::new(s.scratch.root().to_str().unwrap()).unwrap();
    let conversation = Answering {
        answer: answer.map(<[u8]>::to_vec),
        asked: Rc::clone(&s.asked),
    };
    Raw::start_in(
        &confdir,
        &Service::new("t").unwrap(),
        &UserName::new(user).unwrap(),
        Box::new(conversation),
    )
    .map(Login::from_raw)
    .unwrap()
}

/// What the module wrote down, in order.
pub(super) fn events(s: &Setup) -> Vec<String> {
    fs::read_to_string(&s.log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

pub(super) fn asked(s: &Setup) -> Vec<(Style, String)> {
    s.asked
        .borrow()
        .iter()
        .map(|(style, text)| (*style, String::from_utf8_lossy(text).into_owned()))
        .collect()
}

pub(super) const PASSWORD: &[u8] = b"hunter2";
