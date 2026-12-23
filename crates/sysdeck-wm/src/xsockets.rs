//! The sockets of an X display, held by the compositor so that X programs can connect before
//! `xwayland-satellite` runs: it is started when the first one does, and given these sockets.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{SocketAddr, UnixListener};
use std::path::Path;
use std::process;

use rustix::io::{FdFlags, fcntl_setfd};

const DIRECTORY: &str = "/tmp/.X11-unix";

/// The files a display has in `/tmp`: its socket and its lock.
fn paths(number: u32) -> [String; 2] {
    [
        format!("{DIRECTORY}/X{number}"),
        format!("/tmp/.X{number}-lock"),
    ]
}

/// Whether nothing uses the display. What a program that is gone left is cleaned away: the
/// lock holds the number of the process that made it.
pub fn is_free(number: u32) -> bool {
    let [socket, lock] = paths(number);
    let owner = fs::read_to_string(&lock)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok());
    match owner {
        Some(pid) if !Path::new(&format!("/proc/{pid}")).exists() => {
            let _ = fs::remove_file(&socket);
            let _ = fs::remove_file(&lock);
            true
        }
        Some(_) => false,
        None => !Path::new(&socket).exists() && !Path::new(&lock).exists(),
    }
}

/// The files of a display while it is ours: they go when it does.
struct Files(u32);

impl Drop for Files {
    fn drop(&mut self) {
        for path in paths(self.0) {
            let _ = fs::remove_file(path);
        }
    }
}

pub struct XSockets {
    listeners: [UnixListener; 2],
    _files: Files,
}

impl XSockets {
    /// Makes the lock and listens on the socket of the file system and on the abstract one, as
    /// X servers do and X programs try in that order.
    pub fn bind(number: u32) -> io::Result<Self> {
        let [socket, lock] = paths(number);
        if !Path::new(DIRECTORY).exists() {
            fs::create_dir(DIRECTORY)?;
            fs::set_permissions(DIRECTORY, fs::Permissions::from_mode(0o1777))?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o444)
            .open(&lock)?;
        // From here on whatever fails takes the files with it.
        let files = Files(number);
        writeln!(file, "{:>10}", process::id())?;
        let on_disk = UnixListener::bind(&socket)?;
        // Only the user may connect: what `bind` gives depends on the umask of the process.
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        let name = SocketAddr::from_abstract_name(socket.as_bytes())?;
        let abstract_one = UnixListener::bind_addr(&name)?;
        Ok(Self {
            listeners: [on_disk, abstract_one],
            _files: files,
        })
    }

    pub fn listeners(&self) -> &[UnixListener; 2] {
        &self.listeners
    }

    /// Runs `start` with the sockets open to the program it starts: they are closed on exec
    /// for everything else, and only while it starts are they not.
    pub fn lent<T>(&self, start: impl FnOnce(&[RawFd]) -> T) -> io::Result<T> {
        for listener in &self.listeners {
            fcntl_setfd(listener.as_fd(), FdFlags::empty())?;
        }
        let descriptors = self.listeners.each_ref().map(AsRawFd::as_raw_fd);
        let started = start(&descriptors);
        for listener in &self.listeners {
            fcntl_setfd(listener.as_fd(), FdFlags::CLOEXEC)?;
        }
        Ok(started)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use rustix::io::fcntl_getfd;
    use std::os::unix::net::UnixStream;

    #[test]
    fn a_display_is_free_until_it_is_bound_and_free_again_when_it_is_let_go() {
        let number = 9001;
        assert!(is_free(number));
        let sockets = XSockets::bind(number).unwrap();
        assert!(!is_free(number));
        assert!(XSockets::bind(number).is_err());
        drop(sockets);
        assert!(is_free(number));
        assert!(paths(number).iter().all(|path| !Path::new(path).exists()));
    }

    #[test]
    fn a_program_can_connect_by_the_file_and_by_the_abstract_socket() {
        let number = 9002;
        assert!(is_free(number)); // sweeps what a test that was killed left
        let sockets = XSockets::bind(number).unwrap();
        let [socket, _] = paths(number);
        UnixStream::connect(&socket).unwrap();
        let name = SocketAddr::from_abstract_name(socket.as_bytes());
        let name = name.unwrap();
        UnixStream::connect_addr(&name).unwrap();
        for listener in sockets.listeners() {
            listener.accept().unwrap();
        }
    }

    #[test]
    fn the_socket_of_the_file_system_is_for_the_user_alone_whatever_the_umask() {
        let number = 9006;
        assert!(is_free(number)); // sweeps what a test that was killed left
        let before = rustix::process::umask(rustix::fs::Mode::empty());
        let sockets = XSockets::bind(number);
        rustix::process::umask(before);
        let sockets = sockets.unwrap();
        let [socket, _] = paths(number);
        let mode = fs::metadata(&socket).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        drop(sockets);
    }

    #[test]
    fn what_a_program_that_is_gone_left_is_taken_over() {
        let number = 9003;
        let [socket, lock] = paths(number);
        fs::write(&lock, "2147483646\n").unwrap();
        fs::write(&socket, "").unwrap();
        assert!(is_free(number));
        assert!(!Path::new(&lock).exists() && !Path::new(&socket).exists());
    }

    #[test]
    fn a_display_with_a_lock_of_a_live_process_is_not_free() {
        let number = 9004;
        let [_, lock] = paths(number);
        fs::write(&lock, format!("{:>10}\n", process::id())).unwrap();
        assert!(!is_free(number));
        let _ = fs::remove_file(lock);
    }

    #[test]
    fn the_sockets_are_open_to_the_program_only_while_it_starts() {
        let number = 9005;
        assert!(is_free(number)); // sweeps what a test that was killed left
        let sockets = XSockets::bind(number).unwrap();
        let closed_on_exec =
            |l: &UnixListener| fcntl_getfd(l).map(|flags| flags.contains(FdFlags::CLOEXEC));
        assert!(
            sockets
                .listeners()
                .iter()
                .all(|l| closed_on_exec(l) == Ok(true))
        );
        let inside = sockets
            .lent(|descriptors| {
                (
                    descriptors.len(),
                    sockets
                        .listeners()
                        .iter()
                        .all(|l| closed_on_exec(l) == Ok(false)),
                )
            })
            .unwrap();
        assert_eq!(inside, (2, true));
        assert!(
            sockets
                .listeners()
                .iter()
                .all(|l| closed_on_exec(l) == Ok(true))
        );
    }
}
