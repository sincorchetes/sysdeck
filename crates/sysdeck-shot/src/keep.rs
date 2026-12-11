//! What is done with a screenshot: a file, the clipboard and a notification.

use std::collections::HashMap;
use std::env;
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use futures_lite::future::block_on;
use jiff::ZonedDateTime;
use rust_i18n::t;
use zbus::{Connection, Variant};

use crate::image::Image;
use crate::save::{pictures, save};

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";

pub fn keep(image: &Image) -> Result<(), Box<dyn Error>> {
    let file = image.png()?;
    let path = save(&folder()?, &stamp(), &file)?;
    // The file is there: the rest not working does not lose the screenshot.
    if let Err(error) = copy(&file) {
        eprintln!("sysdeck-shot: not copied: {error}");
    }
    tell(&t!("shot.saved"), &path.display().to_string());
    Ok(())
}

pub fn tell_failure(why: &str) {
    tell(&t!("shot.failed"), why);
}

fn folder() -> Result<PathBuf, Box<dyn Error>> {
    let home = PathBuf::from(env::var_os("HOME").ok_or("no home")?);
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let dirs = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let name = t!("shot.folder");
    Ok(pictures(&dirs, &home).join(Path::new(name.as_ref())))
}

fn stamp() -> String {
    let now = ZonedDateTime::now();
    format!(
        "{}-{:02}-{:02}_{:02}-{:02}-{:02}",
        now.year(),
        now.month(),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}

/// Hands the file to `sysdeck-clipboard`, which stays when this program leaves.
fn copy(file: &[u8]) -> Result<(), Box<dyn Error>> {
    let program = env::var_os("SYSDECK_CLIPBOARD").unwrap_or_else(|| "sysdeck-clipboard".into());
    let mut command = Command::new(program);
    command.arg("image/png").stdin(Stdio::piped());
    // Ours came as a connection of its own; it connects as any program, by the public name.
    command.env_remove("WAYLAND_SOCKET");
    if let Some(display) = env::var_os("SYSDECK_WM_DISPLAY") {
        command.env("WAYLAND_DISPLAY", display);
    }
    let mut child = command.spawn()?;
    child
        .stdin
        .take()
        .ok_or("no way in to the clipboard")?
        .write_all(file)?;
    Ok(())
}

fn tell(summary: &str, body: &str) {
    let sent = block_on(async {
        let session = Connection::session().await?;
        let hints: HashMap<&str, Variant<'_>> = HashMap::new();
        let arguments = (
            "sysdeck",
            0u32,
            "",
            summary,
            body,
            Vec::<&str>::new(),
            hints,
            -1i32,
        );
        let to = Some(NOTIFICATIONS);
        let path = "/org/freedesktop/Notifications";
        session
            .call_method(to, path, to, "Notify", &arguments)
            .await
            .map(|_| ())
    });
    if let Err(error) = sent {
        eprintln!("sysdeck-shot: nobody to tell: {error}");
    }
}
