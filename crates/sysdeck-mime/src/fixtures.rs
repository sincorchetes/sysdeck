//! What the tests share: a small catalog, a configuration, and folders on a disk that are
//! removed when they go out of scope, also when a test fails.

use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use crossterm::event::KeyCode;
use sysdeck_mimeapps::{App, Catalog, Config, Dirs, MimeApps, MimeType};
use sysdeck_panel::{Focus, Job, PanelView};

use crate::{
    load::{Loaded, load, rows},
    panel::MimePanel,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct TestDir(PathBuf);

impl TestDir {
    pub fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("sysdeck-mime-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn write(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.0.join(relative)).unwrap_or_default()
    }

    /// Folders with three types and three applications, and no `mimeapps.list`.
    pub fn dirs(&self) -> Dirs {
        self.write("data/mime/types", "text/html\ntext/plain\nimage/png\n");
        self.write(
            "data/mime/text/html.xml",
            "<mime-type><comment>HTML document</comment></mime-type>",
        );
        self.write(
            "data/applications/browser.desktop",
            &desktop("Browser", "text/html;"),
        );
        self.write(
            "data/applications/editor.desktop",
            &desktop("Editor", "text/html;text/plain;"),
        );
        self.write(
            "data/applications/viewer.desktop",
            &desktop("Viewer", "image/png;"),
        );
        self.layout()
    }

    pub fn layout(&self) -> Dirs {
        Dirs {
            config_home: self.0.join("config"),
            config_dirs: vec![],
            data_home: self.0.join("data"),
            data_dirs: vec![],
        }
    }

    pub fn loaded(&self) -> Loaded {
        load(&self.dirs()).unwrap()
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn desktop(name: &str, types: &str) -> String {
    format!("[Desktop Entry]\nType=Application\nName={name}\nExec={name}\nMimeType={types}\n")
}

fn app(id: &str, name: &str, types: &[&str]) -> App {
    App {
        id: id.into(),
        name: name.into(),
        no_display: false,
        mime_types: types.iter().map(|t| (*t).into()).collect(),
    }
}

/// Four types and three applications, in memory.
pub fn catalog() -> Catalog {
    let types = ["audio/mpeg", "image/png", "text/html", "text/plain"].map(|name| MimeType {
        name: name.into(),
        globs: vec![],
    });
    let apps = [
        app("browser.desktop", "Browser", &["text/html"]),
        app("editor.desktop", "Editor", &["text/html", "text/plain"]),
        app("viewer.desktop", "Viewer", &["image/png"]),
    ];
    Catalog::from_parts(types, apps)
}

/// `text/plain` is the Editor's by choice; the rest has no choice.
pub fn loaded() -> Loaded {
    let user = MimeApps::parse("[Default Applications]\ntext/plain=editor.desktop\n").unwrap();
    let (catalog, config) = (catalog(), Config::new(user, vec![]));
    let descriptions = BTreeMap::from([("text/html".to_owned(), "HTML document".to_owned())]);
    let rows = rows(&catalog, &config, &descriptions);
    Loaded {
        catalog,
        config,
        rows,
    }
}

/// A panel on `dirs` that has read the files, as when it is opened.
pub async fn opened(dirs: Dirs) -> MimePanel {
    let mut panel = MimePanel::new(Some(dirs));
    let jobs = panel.on_open();
    settle(&mut panel, jobs).await;
    panel
}

/// Runs the jobs and gives the panel what they say, as the shell does.
pub async fn settle(panel: &mut MimePanel, jobs: Vec<Job>) {
    for job in jobs {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        job.into_future(tx).await;
        while let Ok(update) = rx.try_recv() {
            panel.apply(update.message);
        }
    }
}

/// `shown()` with folders that do not exist, as the draw needs them to show the list.
pub fn drawn() -> MimePanel {
    let mut panel = shown();
    panel.dirs = Some(Dirs {
        config_home: PathBuf::from("/nonexistent/config"),
        config_dirs: vec![],
        data_home: PathBuf::from("/nonexistent/data"),
        data_dirs: vec![],
    });
    panel
}

/// A panel with the in-memory data, no folders behind it.
pub fn shown() -> MimePanel {
    let mut panel = MimePanel::new(None);
    panel.now = Some(Ok(loaded()));
    panel.refilter(None);
    panel
}

/// Presses the keys; how many jobs they asked for.
pub fn press(panel: &mut MimePanel, codes: &[KeyCode]) -> usize {
    codes
        .iter()
        .map(|code| panel.handle_key(*code, Focus::Work).len())
        .sum()
}

/// The keys of the characters of `text`.
pub fn typed(text: &str) -> Vec<KeyCode> {
    text.chars().map(KeyCode::Char).collect()
}
