//! A recording that was paused is several files, one for each time it went on: they are joined
//! into one at the end, without encoding again.

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Where the `n`th piece of the video `file` is written: the first is the file itself; the
/// others are hidden next to it, and are taken away once they are joined.
pub fn part_path(file: &Path, n: usize) -> PathBuf {
    if n == 0 {
        return file.to_owned();
    }
    hidden(file, &format!("part{n}.mp4"))
}

fn hidden(file: &Path, ending: &str) -> PathBuf {
    let stem = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    file.with_file_name(format!(".{stem}.{ending}"))
}

/// The list the program that joins reads: a line for each piece. A name with a quote or a
/// line break could say something else to it, so the quote is escaped and the break refused.
pub fn list_text(parts: &[PathBuf]) -> Result<String, &'static str> {
    let mut text = String::new();
    for part in parts {
        let name = part.as_os_str().as_bytes();
        if name.contains(&b'\n') || name.contains(&b'\r') || name.contains(&0) {
            return Err("the name of a piece has a line break in it");
        }
        let name = part.to_str().ok_or("the name of a piece is not text")?;
        text.push_str(&format!("file '{}'\n", name.replace('\'', "'\\''")));
    }
    Ok(text)
}

/// What the program that joins is told.
pub fn join_arguments(list: &Path, joined: &Path) -> Vec<OsString> {
    let words = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-n",
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
    ];
    let mut out: Vec<OsString> = words.into_iter().map(OsString::from).collect();
    out.push(list.as_os_str().to_owned());
    out.extend(["-c", "copy"].map(OsString::from));
    out.push(joined.as_os_str().to_owned());
    out
}

/// Makes one video of the pieces, in the file of the first, and takes the pieces away. With one
/// there is nothing to do. If it fails the pieces are kept, so that nothing recorded is lost.
pub fn join(encoder: &OsStr, parts: &[PathBuf], wait: Duration) -> Result<(), Box<dyn Error>> {
    let [first, rest @ ..] = parts else {
        return Ok(());
    };
    if rest.is_empty() {
        return Ok(());
    }
    let list = hidden(first, "parts.txt");
    let joined = hidden(first, "joined.mp4");
    let result = run_join(encoder, parts, &list, &joined, wait);
    let _ = fs::remove_file(&list);
    if let Err(error) = result {
        let _ = fs::remove_file(&joined);
        return Err(format!("the pieces could not be joined and are kept: {error}").into());
    }
    // Over the first piece, which is ours, and which the rest are now part of.
    fs::rename(&joined, first)?;
    for part in rest {
        let _ = fs::remove_file(part);
    }
    Ok(())
}

fn run_join(
    encoder: &OsStr,
    parts: &[PathBuf],
    list: &Path,
    joined: &Path,
    wait: Duration,
) -> Result<(), Box<dyn Error>> {
    let text = list_text(parts)?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(list)?
        .write_all(text.as_bytes())?;
    let mut child = Command::new(encoder)
        .args(join_arguments(list, joined))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err("the program that joins failed".into())
            };
        }
        if started.elapsed() > wait {
            let _ = child.kill();
            let _ = child.wait();
            return Err("the program that joins did not finish".into());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests;
