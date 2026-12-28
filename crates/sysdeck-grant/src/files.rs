//! The files, reached from one folder (`/`, or the folder of a test) and never through a symbolic
//! link: every path is opened with `openat2` and `RESOLVE_NO_SYMLINKS`, so a link anywhere on the
//! way is an error and not a way out. What is looked at and what is changed is the descriptor that
//! was opened, never the path again.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::OwnedFd,
    path::{Component, Path},
};

use rustix::{
    fs::{
        AtFlags, Dir, FileType, Gid, Mode, OFlags, ResolveFlags, Uid, fchmod, fchown, fstat, fsync,
        mkdirat, open, openat, openat2, renameat, unlinkat,
    },
    io::Errno,
};

/// Never a link at the end, never a terminal taken, never a wait for the other end of a pipe.
const SAFE: OFlags = OFlags::CLOEXEC
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NOCTTY)
    .union(OFlags::NONBLOCK);
const NO_LINKS: ResolveFlags = ResolveFlags::NO_SYMLINKS.union(ResolveFlags::BENEATH);
/// The folder everything is under: it must be one.
const ROOT: OFlags = OFlags::DIRECTORY
    .union(OFlags::RDONLY)
    .union(OFlags::CLOEXEC);
/// To look at, to list or to change the owner and the mode of. Without `O_DIRECTORY`: with it, a
/// link at the end is "not a folder" and not "a link".
const READ: OFlags = OFlags::RDONLY.union(SAFE);
/// To see what is there and open nothing. `openat2` takes no other flag with `O_PATH`.
const LOOK: OFlags = OFlags::PATH.union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);
/// A new file, which must not be there.
const MAKE: OFlags = OFlags::CREATE
    .union(OFlags::EXCL)
    .union(OFlags::WRONLY)
    .union(SAFE);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    /// A link, a device, a pipe, a socket: nothing a grant is about.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meta {
    pub uid: u32,
    pub gid: u32,
    /// The twelve bits of the mode.
    pub mode: u32,
    pub kind: Kind,
}

fn meta_of(fd: &OwnedFd) -> io::Result<Meta> {
    let stat = fstat(fd)?;
    let kind = match FileType::from_raw_mode(stat.st_mode) {
        FileType::RegularFile => Kind::File,
        FileType::Directory => Kind::Folder,
        _ => Kind::Other,
    };
    Ok(Meta {
        uid: stat.st_uid,
        gid: stat.st_gid,
        mode: stat.st_mode & 0o7777,
        kind,
    })
}

fn must_be_folder(fd: &OwnedFd) -> io::Result<()> {
    match meta_of(fd)?.kind {
        Kind::Folder => Ok(()),
        _ => Err(io::ErrorKind::NotADirectory.into()),
    }
}

/// A file or a folder that was opened, and what it was then.
pub struct Held {
    fd: OwnedFd,
    pub meta: Meta,
}

impl Held {
    /// Gives it this owner (or leaves the one it has), this group and this mode. The rights that
    /// the new mode does not have go first, so that the new group never has, even for a moment,
    /// what the old one had and it is not to have.
    pub fn set(&self, uid: Option<u32>, gid: u32, mode: u32) -> io::Result<()> {
        fchmod(&self.fd, Mode::from_raw_mode(self.meta.mode & mode))?;
        fchown(&self.fd, uid.map(Uid::from_raw), Some(Gid::from_raw(gid)))?;
        fchmod(&self.fd, Mode::from_raw_mode(mode))?;
        Ok(())
    }
}

/// The folder everything is under.
pub struct Root {
    fd: OwnedFd,
}

fn inside(path: &Path) -> &Path {
    let inside = path.strip_prefix("/").unwrap_or(path);
    if inside.as_os_str().is_empty() {
        Path::new(".")
    } else {
        inside
    }
}

fn not_found(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

impl Root {
    pub fn open(root: &Path) -> io::Result<Self> {
        Ok(Self {
            fd: open(root, ROOT, Mode::empty())?,
        })
    }

    fn at(&self, path: &Path) -> io::Result<OwnedFd> {
        Ok(openat2(
            &self.fd,
            inside(path),
            READ,
            Mode::empty(),
            NO_LINKS,
        )?)
    }

    /// What is at `path`, without opening it for anything: a link at its end is `Kind::Other`.
    pub fn meta(&self, path: &Path) -> io::Result<Option<Meta>> {
        match openat2(&self.fd, inside(path), LOOK, Mode::empty(), NO_LINKS) {
            Ok(fd) => meta_of(&fd).map(Some),
            Err(Errno::NOENT) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Opens what is at `path`, to change it.
    pub fn hold(&self, path: &Path) -> io::Result<Held> {
        let fd = self.at(path)?;
        let meta = meta_of(&fd)?;
        Ok(Held { fd, meta })
    }

    /// The bytes of a plain file of at most `most`, and who it belongs to.
    pub fn read(&self, path: &Path, most: usize) -> io::Result<(Vec<u8>, Meta)> {
        let Held { fd, meta } = self.hold(path)?;
        if meta.kind != Kind::File {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "it is not a plain file",
            ));
        }
        let mut bytes = Vec::new();
        let one_more = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
        File::from(fd).take(one_more).read_to_end(&mut bytes)?;
        if bytes.len() > most {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "it is longer than is read",
            ));
        }
        Ok((bytes, meta))
    }

    /// The names in a folder, sorted, or `None` if there is no such folder. A folder with more
    /// than `most` entries is an error; a name that is not text is left out.
    pub fn names(&self, folder: &Path, most: usize) -> io::Result<Option<Vec<String>>> {
        let fd = match self.at(folder) {
            Ok(fd) => fd,
            Err(error) if not_found(&error) => return Ok(None),
            Err(error) => return Err(error),
        };
        must_be_folder(&fd)?;
        let mut names = Vec::new();
        // `.` and `..` are among the entries.
        let most = most.saturating_add(2);
        for (seen, entry) in Dir::read_from(&fd)?.enumerate() {
            if seen >= most {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "it has more entries than are read",
                ));
            }
            if let Ok(name) = entry?.file_name().to_str() {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(Some(names))
    }

    /// The folder at `path`, each part opened from the one before. With `make`, a part that is
    /// not there is made with that mode.
    pub fn folder(&self, path: &Path, make: Option<u32>) -> io::Result<OwnedFd> {
        let flags = READ;
        let mut here = self.at(Path::new("."))?;
        for part in inside(path).components() {
            let name = match part {
                Component::Normal(name) => name,
                Component::CurDir => continue,
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            };
            here = match openat2(&here, name, flags, Mode::empty(), NO_LINKS) {
                Ok(next) => next,
                Err(Errno::NOENT) => {
                    let mode = Mode::from_raw_mode(make.ok_or(io::ErrorKind::NotFound)?);
                    mkdirat(&here, name, mode)?;
                    let made = openat2(&here, name, flags, Mode::empty(), NO_LINKS)?;
                    // Whatever the umask of the one who runs it.
                    fchmod(&made, mode)?;
                    made
                }
                Err(error) => return Err(error.into()),
            };
            must_be_folder(&here)?;
        }
        Ok(here)
    }

    /// Writes a file whole, or not at all: under another name, then moved over `name`. A link that
    /// has that name is replaced, not followed. `make` is the mode of the folders that are not
    /// there.
    pub fn write(
        &self,
        folder: &Path,
        name: &str,
        bytes: &[u8],
        mode: u32,
        make: Option<u32>,
    ) -> io::Result<()> {
        let folder = self.folder(folder, make)?;
        let temporary = format!(".{name}.tmp");
        match unlinkat(&folder, &temporary, AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) => {}
            Err(error) => return Err(error.into()),
        }
        let mut file = File::from(openat(
            &folder,
            &temporary,
            MAKE,
            Mode::from_raw_mode(0o600),
        )?);
        let written = file
            .write_all(bytes)
            .and_then(|()| Ok(fchmod(&file, Mode::from_raw_mode(mode))?))
            .and_then(|()| Ok(fsync(&file)?))
            .and_then(|()| Ok(renameat(&folder, &temporary, &folder, name)?));
        if written.is_err() {
            let _ = unlinkat(&folder, &temporary, AtFlags::empty());
        }
        written?;
        let _ = fsync(&folder);
        Ok(())
    }

    /// Removes a file. Says whether it was there.
    pub fn remove(&self, folder: &Path, name: &str) -> io::Result<bool> {
        let folder = match self.folder(folder, None) {
            Ok(folder) => folder,
            Err(error) if not_found(&error) => return Ok(false),
            Err(error) => return Err(error),
        };
        match unlinkat(&folder, name, AtFlags::empty()) {
            Ok(()) => Ok(true),
            Err(Errno::NOENT) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

/// Whether the error is that of a symbolic link on the way.
pub fn is_link(error: &io::Error) -> bool {
    error.raw_os_error() == Some(Errno::LOOP.raw_os_error())
}

#[cfg(test)]
mod tests;
