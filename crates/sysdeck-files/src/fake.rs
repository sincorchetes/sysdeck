//! A disk in memory, for the tests: folders with entries, files with a preview, paths that
//! fail, and a log of what was read.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use crate::{
    fs::Filesystem,
    model::{Entry, Kind, Listing, Preview, Target},
    ops::{Operation, Pin, Report},
};

#[derive(Default)]
pub struct MemoryFs {
    folders: HashMap<PathBuf, Listing>,
    previews: HashMap<PathBuf, Preview>,
    failing: HashMap<PathBuf, io::ErrorKind>,
    /// Where the trash is, if this disk has one.
    trash: Option<PathBuf>,
    /// Why every operation is refused, when it is to be.
    refusal: Option<String>,
    log: Mutex<Vec<String>>,
}

pub fn entry(name: &str, kind: Kind, size: u64, age: u64) -> Entry {
    Entry {
        name: name.into(),
        kind,
        size,
        age: Some(Duration::from_secs(age)),
        mode: 0o644,
        exact: true,
        origin: None,
        pin: Some(Pin::unknown()),
    }
}

pub fn dir(name: &str) -> Entry {
    Entry {
        mode: 0o755,
        exact: true,
        origin: None,
        ..entry(name, Kind::Dir, 0, 100)
    }
}

pub fn file(name: &str, size: u64) -> Entry {
    entry(name, Kind::File, size, 100)
}

pub fn link_to_dir(name: &str) -> Entry {
    entry(name, Kind::Symlink(Target::Dir), 0, 100)
}

impl MemoryFs {
    pub fn folder(mut self, path: &str, entries: Vec<Entry>) -> Self {
        let listing = Listing {
            entries,
            truncated: false,
        };
        self.folders.insert(path.into(), listing);
        self
    }

    pub fn truncated(mut self, path: &str) -> Self {
        if let Some(listing) = self.folders.get_mut(Path::new(path)) {
            listing.truncated = true;
        }
        self
    }

    pub fn text(mut self, path: &str, lines: &[&str]) -> Self {
        let lines = lines.iter().map(|l| (*l).to_owned()).collect();
        self.previews
            .insert(path.into(), Preview::Text { lines, more: false });
        self
    }

    pub fn shown(mut self, path: &str, preview: Preview) -> Self {
        self.previews.insert(path.into(), preview);
        self
    }

    /// A path that cannot be read, for `kind` of reason.
    pub fn failing(mut self, path: &str, kind: io::ErrorKind) -> Self {
        self.failing.insert(path.into(), kind);
        self
    }

    /// The trash of this disk keeps what it holds in `folder`.
    pub fn trash(mut self, folder: &str) -> Self {
        self.trash = Some(folder.into());
        self
    }

    /// Every operation is refused with `reason`.
    pub fn refusing(mut self, reason: &str) -> Self {
        self.refusal = Some(reason.into());
        self
    }

    /// What was read, in order.
    pub fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn note(&self, line: String) {
        self.log.lock().unwrap().push(line);
    }
}

impl Filesystem for MemoryFs {
    fn list(&self, folder: &Path) -> io::Result<Listing> {
        self.note(format!("list {}", folder.display()));
        if let Some(kind) = self.failing.get(folder) {
            return Err((*kind).into());
        }
        self.folders
            .get(folder)
            .cloned()
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn preview(&self, path: &Path, kind: Kind) -> io::Result<Preview> {
        self.note(format!("preview {}", path.display()));
        if let Some(failed) = self.failing.get(path) {
            return Err((*failed).into());
        }
        match kind {
            Kind::Dir | Kind::Symlink(Target::Dir) => self.list(path).map(Preview::Folder),
            Kind::Symlink(Target::Broken) => Ok(Preview::Broken),
            Kind::Other => Ok(Preview::Special),
            _ => self
                .previews
                .get(path)
                .cloned()
                .ok_or_else(|| io::ErrorKind::NotFound.into()),
        }
    }

    fn trash_folder(&self) -> Option<PathBuf> {
        self.trash.clone()
    }

    fn operate(&self, operation: &Operation) -> Result<Report, String> {
        self.note(format!("operate {operation:?}"));
        match &self.refusal {
            Some(reason) => Err(reason.clone()),
            None => Ok(Report {
                done: 1,
                ..Report::default()
            }),
        }
    }
}

/// A shared disk is a disk, so tests can keep a handle on the one the panel uses.
impl<D: Filesystem> Filesystem for std::sync::Arc<D> {
    fn list(&self, folder: &Path) -> io::Result<Listing> {
        self.as_ref().list(folder)
    }

    fn preview(&self, path: &Path, kind: Kind) -> io::Result<Preview> {
        self.as_ref().preview(path, kind)
    }

    fn trash_folder(&self) -> Option<PathBuf> {
        self.as_ref().trash_folder()
    }

    fn operate(&self, operation: &Operation) -> Result<Report, String> {
        self.as_ref().operate(operation)
    }
}

/// A courier that answers at once, for the tests: which devices there are, how the sending
/// goes, and a record of what it was asked to send.
pub struct FakeCourier {
    pub peers: Result<Vec<crate::send::Peer>, crate::send::Trouble>,
    pub outcome: Option<crate::send::Trouble>,
    pub sent: Mutex<Vec<(crate::send::Peer, Vec<PathBuf>)>>,
    pub mails: Mutex<Vec<(crate::send::Mail, Vec<PathBuf>)>>,
    pub opened: Mutex<Vec<(PathBuf, bool)>>,
}

impl FakeCourier {
    pub fn with(peers: Vec<(&str, &str)>) -> Self {
        Self {
            peers: Ok(peers
                .into_iter()
                .map(|(name, address)| crate::send::Peer {
                    name: name.into(),
                    address: address.into(),
                })
                .collect()),
            outcome: None,
            sent: Mutex::default(),
            mails: Mutex::default(),
            opened: Mutex::default(),
        }
    }
}

impl crate::send::Courier for FakeCourier {
    fn devices(
        &self,
    ) -> futures_util::future::BoxFuture<'_, Result<Vec<crate::send::Peer>, crate::send::Trouble>>
    {
        Box::pin(async move { self.peers.clone() })
    }

    fn send(
        &self,
        peer: crate::send::Peer,
        files: Vec<PathBuf>,
        steps: tokio::sync::mpsc::Sender<crate::send::Step>,
        _cancel: crate::send::Cancel,
    ) -> futures_util::future::BoxFuture<'_, Result<usize, crate::send::Trouble>> {
        Box::pin(async move {
            let count = files.len();
            let _ = steps.try_send(crate::send::Step {
                file: "f".into(),
                number: 1,
                total: count,
                sent: 5,
                size: 10,
            });
            self.sent.lock().unwrap().push((peer, files));
            match &self.outcome {
                Some(trouble) => Err(trouble.clone()),
                None => Ok(count),
            }
        })
    }

    fn open(
        &self,
        path: PathBuf,
        choose: bool,
    ) -> futures_util::future::BoxFuture<'_, Result<(), crate::send::Trouble>> {
        Box::pin(async move {
            self.opened.lock().unwrap().push((path, choose));
            match &self.outcome {
                Some(trouble) => Err(trouble.clone()),
                None => Ok(()),
            }
        })
    }

    fn email(
        &self,
        mail: crate::send::Mail,
        files: Vec<PathBuf>,
    ) -> futures_util::future::BoxFuture<'_, Result<(), crate::send::Trouble>> {
        Box::pin(async move {
            self.mails.lock().unwrap().push((mail, files));
            match &self.outcome {
                Some(trouble) => Err(trouble.clone()),
                None => Ok(()),
            }
        })
    }
}
