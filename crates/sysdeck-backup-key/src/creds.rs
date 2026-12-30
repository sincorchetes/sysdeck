//! The real sealer: `systemd-creds`, run by its absolute path with fixed arguments, no shell, a
//! clean environment, the secret on its standard input and never on a command line, a deadline,
//! and a cap on what it may print.

use std::fs::{self, Permissions};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use crate::{
    error::SealError,
    mode::{CredName, Sealing},
    sealer::Sealer,
    secret::{MAX_SECRET, Secret},
};

/// A credential, once decrypted, is a key of ours; this much and no more is read.
const MAX_OUTPUT: u64 = MAX_SECRET as u64;
const POLL: Duration = Duration::from_millis(10);
const BUSY_TRIES: u32 = 20;
const BUSY_WAIT: Duration = Duration::from_millis(25);

pub struct SystemdCreds {
    program: PathBuf,
    deadline: Duration,
}

/// What the program said. It may be a key, so it is wiped when it is let go, also when the
/// program failed after it printed some of it (finding A-30 of the audit of 2026-12-29).
struct Ran {
    ok: bool,
    stdout: Zeroizing<Vec<u8>>,
}

impl SystemdCreds {
    /// `program` is the absolute path of `systemd-creds`; it is not looked up in `PATH`.
    pub fn new(program: &Path, deadline: Duration) -> Result<Self, SealError> {
        if !program.is_absolute() {
            return Err(SealError::Unavailable);
        }
        Ok(Self {
            program: program.to_path_buf(),
            deadline,
        })
    }

    fn run(&self, args: &[String], stdin: Option<&[u8]>) -> Result<Ran, SealError> {
        let mut command = Command::new(&self.program);
        command
            .args(args)
            .env_clear()
            .env("LC_ALL", "C")
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = spawn(&mut command)?;
        // The secret is written from a thread of its own, so that a program that does not read it
        // cannot stop this one, and the pipe is closed to tell it that this is all.
        let writer = child
            .stdin
            .take()
            // The copy that goes to the thread is wiped when the thread is done with it.
            .zip(stdin.map(|bytes| Zeroizing::new(bytes.to_vec())))
            .map(|(mut pipe, bytes)| {
                thread::spawn(move || {
                    let _ = pipe.write_all(&bytes);
                })
            });
        let mut out = child.stdout.take().ok_or(SealError::Failed)?;
        let reader = thread::spawn(move || {
            // Room for all that is read, so that no growing leaves a copy behind.
            let mut bytes = Zeroizing::new(Vec::with_capacity(MAX_SECRET + 1));
            let _ = (&mut out).take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
            bytes
        });
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() < self.deadline => thread::sleep(POLL),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(SealError::TimedOut);
                }
                Err(_) => return Err(SealError::Failed),
            }
        };
        if let Some(writer) = writer {
            let _ = writer.join();
        }
        let stdout = reader.join().map_err(|_| SealError::Failed)?;
        if stdout.len() as u64 > MAX_OUTPUT {
            return Err(SealError::TooLong);
        }
        Ok(Ran {
            ok: status.success(),
            stdout,
        })
    }
}

impl Sealer for SystemdCreds {
    /// `systemd-creds has-tpm2` ends 0 only when everything is there, firmware included; it ends
    /// otherwise with `partial` and a list of what is (`+driver`) and is not (`-firmware`). Sealing
    /// needs the driver and the libraries and nothing of the firmware, so that is what is asked: a
    /// machine whose firmware does not say it has a TPM2 (a virtual one) can still seal to it.
    fn tpm2_available(&mut self) -> bool {
        let Ok(ran) = self.run(&["has-tpm2".to_owned()], None) else {
            return false;
        };
        let said = String::from_utf8_lossy(&ran.stdout);
        let has = |what: &str| said.lines().any(|line| line.trim() == what);
        ran.ok || (has("+driver") && has("+libraries"))
    }

    fn seal(
        &mut self,
        name: &CredName,
        secret: &Secret,
        how: &Sealing,
        to: &Path,
    ) -> Result<(), SealError> {
        if fs::symlink_metadata(to).is_ok() {
            return Err(SealError::Exists);
        }
        // Made beside the file and renamed over nothing, so that a credential that is half written
        // is never the one a unit finds.
        let mut staged = to.as_os_str().to_owned();
        staged.push(".new");
        let staged = PathBuf::from(staged);
        if fs::symlink_metadata(&staged).is_ok() {
            return Err(SealError::Exists);
        }
        let mut args = vec!["encrypt".to_owned(), format!("--name={}", name.as_str())];
        args.extend(how.arguments());
        args.push("-".to_owned());
        args.push(staged.display().to_string());
        let done = self.run(&args, Some(secret.expose()));
        let sealed = matches!(&done, Ok(ran) if ran.ok) && staged.is_file();
        let finished = sealed
            .then(|| fs::set_permissions(&staged, Permissions::from_mode(0o600)))
            .and_then(Result::ok)
            .and_then(|()| fs::hard_link(&staged, to).ok());
        let _ = fs::remove_file(&staged);
        match (done, finished) {
            (Ok(_), Some(())) => Ok(()),
            (Err(why), _) => Err(why),
            (Ok(_), None) => Err(SealError::Failed),
        }
    }

    fn unseal(&mut self, name: &CredName, from: &Path) -> Result<Secret, SealError> {
        let args = [
            "decrypt".to_owned(),
            format!("--name={}", name.as_str()),
            from.display().to_string(),
            "-".to_owned(),
        ];
        let mut ran = self.run(&args, None)?;
        if !ran.ok {
            return Err(SealError::Failed);
        }
        // The bytes move into the secret, which wipes them; the empty place left is wiped too.
        Secret::new(std::mem::take(&mut *ran.stdout)).map_err(|_| SealError::Failed)
    }
}

/// A program that is being replaced (a package update, or a file that another thread has just
/// written and a `fork` still holds) is briefly busy to `exec`: that, and only that, is tried again
/// a few times.
fn spawn(command: &mut Command) -> Result<std::process::Child, SealError> {
    for _ in 0..BUSY_TRIES {
        match command.spawn() {
            Ok(child) => return Ok(child),
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                thread::sleep(BUSY_WAIT);
            }
            Err(_) => return Err(SealError::Unavailable),
        }
    }
    Err(SealError::Unavailable)
}
