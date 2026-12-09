//! A greetd that answers with a script, for the tests of the screen.

use std::{collections::VecDeque, io};

use sysdeck_entry::catalog::Session;

use crate::ipc::{ErrorKind, Greetd, MessageKind, Request, Response};

pub struct Script {
    replies: VecDeque<Response>,
    broken: bool,
}

impl Script {
    pub fn new(replies: Vec<Response>) -> Self {
        Self {
            replies: replies.into(),
            broken: false,
        }
    }

    /// A greetd whose socket fails on every call.
    pub fn broken() -> Self {
        Self {
            replies: VecDeque::new(),
            broken: true,
        }
    }
}

impl Greetd for Script {
    fn call(&mut self, _: &Request) -> io::Result<Response> {
        if self.broken {
            return Err(io::Error::other("the socket is gone"));
        }
        Ok(self.replies.pop_front().unwrap_or(Response::Success))
    }
}

pub fn password_prompt() -> Response {
    Response::AuthMessage {
        auth_message_type: MessageKind::Secret,
        auth_message: "Password:".to_owned(),
    }
}

pub fn wrong_password() -> Response {
    Response::Error {
        error_type: ErrorKind::AuthError,
        description: "denied".to_owned(),
    }
}

pub fn session(name: &str) -> Session {
    Session {
        id: name.to_owned(),
        name: name.to_owned(),
        command: vec![format!("{name}-session")],
        desktops: vec![name.to_owned()],
    }
}
