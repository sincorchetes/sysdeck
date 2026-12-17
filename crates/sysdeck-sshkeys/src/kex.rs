//! Whether the OpenSSH of the machine agrees on keys in a way that a quantum computer cannot
//! undo later: the **post-quantum hybrid key exchanges** (`sntrup761x25519-sha512` since
//! OpenSSH 9.0, `mlkem768x25519-sha256` since 9.9, the default since 10.0). There is no key of
//! signatures that is post-quantum in OpenSSH yet, so there is nothing for the keys to move to;
//! what protects a session recorded today is this exchange. See `docs/design/sshkeys.md`.
//!
//! **Documented exception (2026-12-17):** to know what the installed OpenSSH has, `ssh -Q kex`
//! is run once when the panel opens, the one process of this panel. It only prints a list: no
//! network, no shell, a fixed place for the program, a cleared environment, no standard input,
//! at most five seconds and 16 KiB read.

use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

/// Where `ssh` is looked for: a fixed list, never the `PATH` of whoever started the panel.
const PLACES: [&str; 4] = [
    "/usr/bin",
    "/bin",
    "/usr/local/bin",
    "/run/current-system/sw/bin",
];
const WAIT: Duration = Duration::from_secs(5);
const MAX_OUTPUT: u64 = 16 * 1024;
const MAX_CONFIG: u64 = 64 * 1024;
const MAX_NAMES: usize = 64;
const MAX_NAME: usize = 64;
/// What the names of the exchanges that are post-quantum have in them.
const POST_QUANTUM: [&str; 3] = ["sntrup", "mlkem", "kyber"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Kex {
    /// Not looked at, or there is no `ssh` to ask.
    #[default]
    Unknown,
    /// This OpenSSH has no post-quantum exchange: it is older than 9.0 or built without.
    Missing,
    /// It has them and the configuration of the user leaves none to be used.
    Off,
    /// It has them, and these are the ones that will be used.
    On(Vec<String>),
}

fn is_post_quantum(name: &str) -> bool {
    POST_QUANTUM.iter().any(|word| name.contains(word))
}

/// The names in the answer of `ssh -Q kex`: one a line, letters, digits and `@ . _ -`.
pub fn names(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|name| {
            !name.is_empty()
                && name.len() <= MAX_NAME
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '_' | '-'))
        })
        .take(MAX_NAMES)
        .map(str::to_owned)
        .collect()
}

/// Whether `pattern` (with `*` and `?`, as `ssh` reads them) fits `name`.
fn fits(pattern: &str, name: &str) -> bool {
    fn go(p: &[u8], n: &[u8]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some(b'*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some(b'?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    go(pattern.as_bytes(), name.as_bytes())
}

/// The value of the first `KexAlgorithms` that holds for every host: before any `Host` or
/// `Match` block, or in a `Host *` one. `Include` is not followed.
fn configured(config: &str) -> Option<String> {
    let mut scoped = false;
    for line in config.lines().map(str::trim) {
        let (word, rest) = line
            .split_once(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or((line, ""));
        let rest = rest
            .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
            .trim();
        match word.to_ascii_lowercase().as_str() {
            "host" => scoped = rest != "*",
            "match" => scoped = !rest.eq_ignore_ascii_case("all"),
            "kexalgorithms" if !scoped => return Some(rest.to_owned()),
            _ => {}
        }
    }
    None
}

/// What will be used of `supported` once `value` of `KexAlgorithms` is applied, as `ssh` does:
/// a plain list replaces the default, `+` adds to it, `-` takes from it and `^` puts first.
fn applied(supported: &[String], value: &str) -> Vec<String> {
    let default = supported.to_vec();
    let (mode, list) = match value.chars().next() {
        Some(mode @ ('+' | '-' | '^')) => (Some(mode), &value[1..]),
        _ => (None, value),
    };
    let patterns: Vec<&str> = list
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let matching = |name: &String| patterns.iter().any(|p| fits(p, name));
    match mode {
        Some('-') => default.into_iter().filter(|n| !matching(n)).collect(),
        Some('^') => {
            let (first, rest): (Vec<String>, Vec<String>) =
                default.into_iter().partition(&matching);
            first.into_iter().chain(rest).collect()
        }
        Some(_) => default,
        None => default.into_iter().filter(matching).collect(),
    }
}

/// What the OpenSSH that offers `supported` will use, with the configuration `config` of the user.
pub fn judge(supported: &[String], config: &str) -> Kex {
    if !supported.iter().any(|name| is_post_quantum(name)) {
        return Kex::Missing;
    }
    let used = match configured(config) {
        Some(value) => applied(supported, &value),
        None => supported.to_vec(),
    };
    let mine: Vec<String> = used
        .into_iter()
        .filter(|name| is_post_quantum(name))
        .collect();
    if mine.is_empty() {
        Kex::Off
    } else {
        Kex::On(mine)
    }
}

/// `ssh -Q kex`, run from the first of `places` that has an `ssh`. `None` if there is none, it
/// does not answer in time, or it fails.
pub fn query(places: &[&Path]) -> Option<Vec<String>> {
    let program = places
        .iter()
        .map(|dir| dir.join("ssh"))
        .find(|path| path.is_file())?;
    let mut child = Command::new(program)
        .args(["-Q", "kex"])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Read while it runs, so that an answer longer than a pipe holds does not stop it, and no
    // more than `MAX_OUTPUT` is kept.
    let stdout = child.stdout.take()?;
    let (said, answer) = mpsc::channel();
    std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stdout.take(MAX_OUTPUT).read_to_end(&mut output);
        let _ = said.send(output);
    });
    let output = answer.recv_timeout(WAIT);
    // It has said all it had (or all that is kept): it is given a moment to leave, so that how it
    // left is known, and what is still running after that is cut off.
    let mut finished = child.try_wait().ok()?;
    for _ in 0..40 {
        if finished.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        finished = child.try_wait().ok()?;
    }
    if finished.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    match (output, finished) {
        // A program that wrote more than is kept is stopped by the closed pipe, and that is not
        // a failure of it; what failed is one that stopped before it said all it had.
        (Ok(output), Some(status)) if !status.success() && output.len() < MAX_OUTPUT as usize => {
            None
        }
        (Ok(output), _) => Some(names(&String::from_utf8_lossy(&output))),
        (Err(_), _) => None,
    }
}

/// The state of the machine: what its `ssh` offers and what `~/.ssh/config` leaves of it.
pub fn check(home: &Path) -> Kex {
    let places: Vec<&Path> = PLACES.iter().map(Path::new).collect();
    check_in(&places, home)
}

/// The same, looking for `ssh` in `places`.
pub fn check_in(places: &[&Path], home: &Path) -> Kex {
    let Some(supported) = query(places) else {
        return Kex::Unknown;
    };
    // Read as it is, with its lines: it is looked into and never drawn, and a file that is not
    // UTF-8 is read as far as it goes.
    let mut config = Vec::new();
    if let Ok(file) = std::fs::File::open(home.join(".ssh").join("config")) {
        let _ = file.take(MAX_CONFIG).read_to_end(&mut config);
    }
    judge(&supported, &String::from_utf8_lossy(&config))
}

#[cfg(test)]
mod tests;
