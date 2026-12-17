//! The login window of a VPN plugin, for the plugins whose login is not a password (an SSO page
//! in a browser, as OpenConnect does): NetworkManager does not open it, the agent of the session
//! does, as `nm-applet` and the shell of GNOME do. The plugin names the program in its `.name`
//! file (`auth-dialog=`); it is started as the user, is given what the connection holds on its
//! input, and says on its output what it got (the cookie, for OpenConnect).
//!
//! Everything it says is untrusted: pairs, names and values are bounded, and what is not a
//! well-formed name is left out.

use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use tokio::sync::oneshot;

use super::fields::well_formed;

/// Where the plugins say where they are (`/run/current-system` is NixOS).
pub const PLUGIN_DIRS: [&str; 4] = [
    "/run/current-system/sw/lib/NetworkManager/VPN",
    "/etc/NetworkManager/VPN",
    "/usr/lib/NetworkManager/VPN",
    "/usr/lib64/NetworkManager/VPN",
];
/// The plugins whose login is a window of the plugin and not a password. The others are asked
/// for their password as before.
pub const SERVICES: [&str; 1] = ["org.freedesktop.NetworkManager.openconnect"];
/// How long what it said is waited for once it is gone.
const DRAIN: Duration = Duration::from_secs(2);
/// How long the user has to log in.
pub const WAIT: Duration = Duration::from_secs(300);

const MAX_FILES: usize = 64;
const MAX_NAME_FILE: u64 = 8 * 1024;
/// Most bytes the program may say, pairs and values the most that are taken.
const MAX_OUTPUT: u64 = 64 * 1024;
const MAX_PAIRS: usize = 16;
const MAX_VALUE: usize = 16 * 1024;
/// What the program says of itself, and how much of it goes in a reason.
const MAX_ERRORS: u64 = 4 * 1024;
const MAX_REASON: usize = 300;
const MAX_ITEMS: usize = 64;
const MAX_ITEM: usize = 1024;

/// What the program is told of the connection.
#[derive(Debug, Default)]
pub struct Request {
    pub uuid: String,
    pub id: String,
    pub service: String,
    pub data: HashMap<String, String>,
    pub secrets: HashMap<String, String>,
}

/// The program of the plugin of `service` that asks the user to log in, if the plugin is one of
/// those that need it and says so in a file of root.
pub fn find(dirs: &[PathBuf], service: &str) -> Option<PathBuf> {
    find_owned_by(dirs, service, 0)
}

/// [`find`], with the owner that the file of the plugin must have: root, but for the tests.
pub fn find_owned_by(dirs: &[PathBuf], service: &str, owner: u32) -> Option<PathBuf> {
    if !SERVICES.contains(&service) {
        return None;
    }
    dirs.iter().find_map(|dir| find_in(dir, service, owner))
}

fn find_in(dir: &Path, service: &str, owner: u32) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .take(MAX_FILES)
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "name"))
        .find_map(|path| program_of(&path, service, owner))
}

/// A file that only root can write, naming this service and a program to log in with.
fn program_of(file: &Path, service: &str, owner: u32) -> Option<PathBuf> {
    let meta = fs::metadata(file).ok()?;
    if !meta.is_file()
        || meta.uid() != owner
        || meta.mode() & 0o022 != 0
        || meta.len() > MAX_NAME_FILE
    {
        return None;
    }
    let text = fs::read_to_string(file).ok()?;
    let (mut section, mut named, mut program) = ("", false, None);
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
        } else if let Some((key, value)) = line.split_once('=') {
            match (section, key.trim()) {
                ("VPN Connection", "service") => named = value.trim() == service,
                ("GNOME", "auth-dialog") => program = Some(PathBuf::from(value.trim())),
                _ => {}
            }
        }
    }
    let program = program.filter(|path| path.is_absolute() && path.is_file());
    named.then_some(program).flatten()
}

fn item_ok(text: &str) -> bool {
    text.len() <= MAX_ITEM && !text.contains(['\n', '\0'])
}

/// What goes in: one key and one value on a line each, for the data and the secrets, and the end.
fn input_of(request: &Request) -> String {
    let mut input = String::new();
    let items = |kind: &str, map: &HashMap<String, String>, out: &mut String| {
        for (key, value) in map
            .iter()
            .filter(|(k, v)| item_ok(k) && item_ok(v))
            .take(MAX_ITEMS)
        {
            out.push_str(&format!("{kind}_KEY={key}\n{kind}_VAL={value}\n"));
        }
    };
    items("DATA", &request.data, &mut input);
    items("SECRET", &request.secrets, &mut input);
    input.push_str("DONE\n\n");
    input
}

/// What the program said: a name and a value on a line each, until an empty line.
pub fn parse_output(text: &str) -> Vec<(String, String)> {
    let mut lines = text.split('\n');
    let mut pairs = Vec::new();
    while let (Some(key), Some(value)) = (lines.next(), lines.next()) {
        if key.is_empty() || pairs.len() >= MAX_PAIRS {
            break;
        }
        let fit = well_formed(key) && value.len() <= MAX_VALUE && !value.contains('\0');
        if fit {
            pairs.push((key.to_owned(), value.to_owned()));
        }
    }
    pairs
}

/// Why the user did not log in, in a line that NetworkManager can write down.
fn reason(what: &str, said: &[u8]) -> String {
    let text: String = String::from_utf8_lossy(said)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let text = text.trim();
    // The end of what it said is the part that says why.
    let tail: String = text
        .chars()
        .rev()
        .take(MAX_REASON)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if tail.is_empty() {
        what.to_owned()
    } else {
        format!("{what}: {tail}")
    }
}

fn run(program: &Path, request: &Request, wait: Duration) -> Result<Vec<(String, String)>, String> {
    let mut child = Command::new(program)
        .args([
            "-u",
            &request.uuid,
            "-n",
            &request.id,
            "-s",
            &request.service,
            "-i",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("the login program did not start: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no input for the login program")?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or("no output of the login program")?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or("no errors of the login program")?;
    // A program that does not read its input is not waited on.
    let _ = stdin.write_all(input_of(request).as_bytes());
    drop(stdin);
    // Read on a thread of its own, and not waited on for ever: something the program started may
    // keep the pipe open after it is gone.
    let (sent, said) = mpsc::channel();
    thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stdout.by_ref().take(MAX_OUTPUT).read_to_end(&mut text);
        let _ = sent.send(text);
    });
    let (sent_errors, errors) = mpsc::channel();
    thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.by_ref().take(MAX_ERRORS).read_to_end(&mut text);
        let _ = sent_errors.send(text);
    });
    let deadline = Instant::now() + wait;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let said = said.recv_timeout(DRAIN).unwrap_or_default();
    let complained = errors.recv_timeout(DRAIN).unwrap_or_default();
    let Some(status) = status else {
        return Err("the login program took too long".into());
    };
    let pairs = parse_output(&String::from_utf8_lossy(&said));
    if status.success() && !pairs.is_empty() {
        return Ok(pairs);
    }
    let what = if status.success() {
        "the login program said nothing".to_owned()
    } else {
        format!("the login program ended with {status}")
    };
    Err(reason(&what, &complained))
}

/// Runs the program and waits for what it says, on a thread of its own: the one that serves the
/// bus must not wait for a person. `None` is that the user did not log in.
pub async fn ask(
    program: PathBuf,
    request: Request,
    wait: Duration,
) -> Result<Vec<(String, String)>, String> {
    let (tx, rx) = oneshot::channel();
    thread::spawn(move || {
        let _ = tx.send(run(&program, &request, wait));
    });
    rx.await
        .unwrap_or_else(|_| Err("the login program was lost".into()))
}

#[cfg(test)]
mod tests;
