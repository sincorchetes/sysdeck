//! `sysdeck --open mail|web`: the keys of the keyboard that start the program that opens an
//! address of the mail or of the web. Which program is the one the user chose for the type
//! (`sysdeck-mimeapps`, no `xdg-open` and no process to ask), and it is started as the launcher
//! starts any program: a transient unit of the user.

use sysdeck_apps::{
    backend::{Action, Apps, Outcome, SessionApps},
    model::DesktopApp,
};
use sysdeck_mimeapps::{Catalog, Config, Dirs};

/// What a key asks to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opener {
    Mail,
    Web,
}

impl Opener {
    /// From the word a key bind passes.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "mail" => Some(Self::Mail),
            "web" => Some(Self::Web),
            _ => None,
        }
    }

    /// The type that the program is asked for: the address of the mail, or of a page.
    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Mail => "x-scheme-handler/mailto",
            Self::Web => "x-scheme-handler/https",
        }
    }
}

/// The application that is started: the one the user's files choose, if the launcher knows it
/// and it needs no terminal (there is none to put it in, so it is not started blind).
fn choose<'a>(catalog: &'a [DesktopApp], default: Option<&str>) -> Result<&'a DesktopApp, String> {
    let id = default.ok_or("no application is chosen for it")?;
    let app = catalog
        .iter()
        .find(|app| app.desktop_id == id)
        .ok_or_else(|| format!("{id} is not an application that can be started"))?;
    if app.terminal {
        return Err(format!("{id} needs a terminal"));
    }
    Ok(app)
}

/// The id of the desktop file of the program for a type, from the files of the user and the
/// system that `dirs` says.
fn default_in(dirs: &Dirs, opener: Opener) -> Result<Option<String>, String> {
    let config = Config::load(dirs).map_err(|error| error.to_string())?;
    let catalog = Catalog::load(dirs);
    Ok(config.resolve(&catalog, opener.mime_type()).default)
}

/// Starts the program for the key. The error is a sentence for the log: a key has no screen to
/// say it on.
pub async fn open(opener: Opener) -> Result<(), String> {
    let dirs = Dirs::from_env().ok_or("no home folder to read the applications from")?;
    let default = default_in(&dirs, opener)?;
    let apps = SessionApps::default();
    let snapshot = apps
        .read()
        .await
        .map_err(|trouble| format!("{trouble:?}"))?;
    let app = choose(&snapshot.catalog, default.as_deref())?;
    let launch = Action::LaunchTransient {
        name: app.name.clone(),
        program: app.program.clone(),
        args: app.args.clone(),
        gpu: None,
    };
    match apps.act(launch).await {
        Ok(Outcome::Launched(_) | Outcome::Done) => Ok(()),
        Ok(other) => Err(format!("unexpected answer: {other:?}")),
        Err(trouble) => Err(format!("{trouble:?}")),
    }
}

#[cfg(test)]
mod tests;
