//! One conversation with the helper: it asks, the agent answers.

use std::io;

use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    process::Child,
};

use crate::line::{self, Event};

pub struct Session {
    reader: BufReader<Box<dyn AsyncRead + Send + Unpin>>,
    writer: Box<dyn AsyncWrite + Send + Unpin>,
    /// A helper we spawned: kept so it is killed when the session ends.
    _child: Option<Child>,
}

impl Session {
    pub(crate) fn new(
        reader: Box<dyn AsyncRead + Send + Unpin>,
        writer: Box<dyn AsyncWrite + Send + Unpin>,
        child: Option<Child>,
    ) -> Self {
        Self {
            reader: BufReader::new(reader),
            writer,
            _child: child,
        }
    }

    /// The next thing the helper says. A helper that closes the connection without a
    /// verdict has failed.
    pub async fn next_event(&mut self) -> io::Result<Event> {
        let mut text = String::new();
        let read = self.reader.read_line(&mut text).await?;
        Ok(if read == 0 {
            Event::Done(false)
        } else {
            line::parse(&text)
        })
    }

    /// Sends the answer to a prompt. The protocol is one line per answer, so line
    /// breaks cannot be part of it.
    pub async fn answer(&mut self, text: &str) -> io::Result<()> {
        // Written piece by piece: no copy of an answer, which is a password, is made here.
        for piece in text.split(['\r', '\n']) {
            self.writer.write_all(piece.as_bytes()).await?;
        }
        self.writer.write_all(b"\n").await?;
        self.writer.flush().await
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, duplex};

    use super::*;

    /// A session whose helper is the other end of the returned stream.
    fn session() -> (Session, tokio::io::DuplexStream) {
        let (ours, helper) = duplex(1024);
        let (read, write) = tokio::io::split(ours);
        (Session::new(Box::new(read), Box::new(write), None), helper)
    }

    #[tokio::test]
    async fn the_events_come_in_the_order_the_helper_wrote_them() {
        let (mut session, mut helper) = session();
        helper
            .write_all(b"PAM_PROMPT_ECHO_OFF Password: \nSUCCESS\n")
            .await
            .unwrap();
        assert_eq!(
            session.next_event().await.unwrap(),
            Event::Prompt {
                text: "Password: ".into(),
                echo: false
            }
        );
        assert_eq!(session.next_event().await.unwrap(), Event::Done(true));
    }

    #[tokio::test]
    async fn a_helper_that_hangs_up_has_failed() {
        let (mut session, helper) = session();
        drop(helper);
        assert_eq!(session.next_event().await.unwrap(), Event::Done(false));
    }

    #[tokio::test]
    async fn an_answer_is_one_line() {
        let (mut session, mut helper) = session();
        session.answer("hun\nter2\r").await.unwrap();
        drop(session);
        let mut got = String::new();
        helper.read_to_string(&mut got).await.unwrap();
        assert_eq!(got, "hunter2\n");
    }
}
