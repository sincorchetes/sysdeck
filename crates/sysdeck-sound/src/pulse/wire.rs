//! One connection to the server: logging in, and asking and telling in turn.

use std::{ffi::CString, io::BufReader, os::unix::net::UnixStream, time::Duration};

use pulseaudio::protocol::{
    self, AuthParams, AuthReply, Command, CommandReply, Prop, Props, SetClientNameReply,
};

use crate::sound::Trouble;

/// How long the server has to answer before the connection is given up.
const PATIENCE: Duration = Duration::from_secs(3);
/// The length a server expects of a cookie: any other is an invalid request.
const COOKIE: usize = 256;

pub(super) struct Conn {
    socket: BufReader<UnixStream>,
    version: u16,
    sequence: u32,
}

impl Conn {
    pub(super) fn open() -> Result<Self, Trouble> {
        let path = pulseaudio::socket_path_from_env().ok_or(Trouble::NoServer)?;
        let stream = UnixStream::connect(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => {
                Trouble::NoServer
            }
            _ => other(&e),
        })?;
        stream
            .set_read_timeout(Some(PATIENCE))
            .map_err(|e| other(&e))?;
        stream
            .set_write_timeout(Some(PATIENCE))
            .map_err(|e| other(&e))?;
        let mut conn = Self {
            socket: BufReader::new(stream),
            version: protocol::MAX_VERSION,
            sequence: 0,
        };
        let kept = pulseaudio::cookie_path_from_env().and_then(|path| std::fs::read(path).ok());
        let cookie = cookie(kept);
        let auth = AuthParams {
            version: protocol::MAX_VERSION,
            supports_shm: false,
            supports_memfd: false,
            cookie,
        };
        let reply: AuthReply = conn.ask(&Command::Auth(auth))?;
        conn.version = reply.version.min(protocol::MAX_VERSION);
        let mut props = Props::new();
        props.set(
            Prop::ApplicationName,
            CString::new("sysdeck").unwrap_or_default(),
        );
        let _: SetClientNameReply = conn.ask(&Command::SetClientName(props))?;
        Ok(conn)
    }

    fn send(&mut self, command: &Command) -> Result<(), Trouble> {
        self.sequence += 1;
        protocol::write_command_message(self.socket.get_mut(), self.sequence, command, self.version)
            .map_err(|e| other(&e))
    }

    /// Asks something and reads the answer.
    pub(super) fn ask<T: CommandReply>(&mut self, command: &Command) -> Result<T, Trouble> {
        self.send(command)?;
        protocol::read_reply_message::<T>(&mut self.socket, self.version)
            .map(|(_, reply)| reply)
            .map_err(|e| other(&e))
    }

    /// Waits a moment for the next event of a subscription. `Ok(true)` is that one came and
    /// `Ok(false)` that nothing did, so the caller can look at whether it is still wanted. The
    /// wait is on the buffer, so a pause with nothing to read cannot cut a message in two.
    pub(super) fn next_event(&mut self) -> Result<bool, Trouble> {
        use std::io::{BufRead, ErrorKind};
        match self.socket.fill_buf() {
            Ok([]) => Err(Trouble::Other(
                "the sound server closed the connection".into(),
            )),
            Ok(_) => protocol::read_command_message(&mut self.socket, self.version)
                .map(|(_, command)| matches!(command, Command::SubscribeEvent(_)))
                .map_err(|e| other(&e)),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Ok(false),
            Err(e) => Err(other(&e)),
        }
    }

    /// Tells the server to do something and waits for it to say it did.
    pub(super) fn tell(&mut self, command: &Command) -> Result<(), Trouble> {
        self.send(command)?;
        protocol::read_ack_message(&mut self.socket)
            .map(|_| ())
            .map_err(|e| other(&e))
    }
}

/// The cookie of the user, or zeros where there is none yet (a user for whom no other program
/// made one): `pipewire-pulse` takes any, as its socket is the user's own.
fn cookie(kept: Option<Vec<u8>>) -> Vec<u8> {
    kept.filter(|cookie| cookie.len() == COOKIE)
        .unwrap_or_else(|| vec![0; COOKIE])
}

fn other(error: &dyn std::fmt::Display) -> Trouble {
    Trouble::Other(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cookie_of_the_wrong_length_or_none_is_sent_as_zeros() {
        let kept = vec![7; COOKIE];
        assert_eq!(cookie(Some(kept.clone())), kept);
        for missing in [None, Some(vec![]), Some(vec![7; 100])] {
            assert_eq!(cookie(missing), vec![0; 256]);
        }
    }
}
