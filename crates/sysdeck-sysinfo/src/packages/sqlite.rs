//! The package managers that keep an SQLite file: Nix and rpm.
//!
//! The file is opened **read-only and immutable** (SQLite then takes no lock and writes nothing, not
//! even a journal) and the query is cut off after a few seconds, so a database that is huge or
//! made to be slow cannot hold the job. Nothing is taken from it but a number.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use rusqlite::{Connection, OpenFlags};

const LIMIT: Duration = Duration::from_secs(5);
/// How many links of a profile are followed to find the store path it points to.
const MOST_LINKS: usize = 8;
const STORE: &str = "/nix/store/";

/// The database at `path`, read-only, or `None`. A path with the characters that mean something
/// in a URI is refused, because SQLite is given one.
fn open(path: &Path) -> Option<Connection> {
    let text = path.to_str()?;
    if text.contains(['?', '#', '%']) {
        return None;
    }
    let mut connection = Connection::open_with_flags(
        format!("file:{text}?immutable=1&mode=ro"),
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let start = Instant::now();
    connection
        .progress_handler(1000, Some(move || start.elapsed() > LIMIT))
        .ok()?;
    Some(connection)
}

/// The store path a link under `root` leads to, following up to a few links, as the machine
/// itself would (an absolute link is under `root` too): `/run/current-system` is one hop.
fn store_path(root: &Path, link: &Path) -> Option<String> {
    let mut at: PathBuf = if link.is_absolute() {
        link.to_path_buf()
    } else {
        root.join(link)
    };
    for _ in 0..MOST_LINKS {
        let target = std::fs::read_link(&at).ok()?;
        let text = target.to_str()?;
        if text.starts_with(STORE) {
            return Some(text.trim_end_matches('/').to_owned());
        }
        at = if target.is_absolute() {
            root.join(target.strip_prefix("/").ok()?)
        } else {
            at.parent()?.join(target)
        };
    }
    None
}

/// How many store paths the closure of what `link` leads to holds: what that system or profile
/// needs, itself included.
pub fn nix(root: &Path, link: &Path) -> Option<usize> {
    let store = store_path(root, link)?;
    let connection = open(&root.join("nix/var/nix/db/db.sqlite"))?;
    let count: i64 = connection
        .query_row(
            "WITH RECURSIVE closure(id) AS (
                 SELECT id FROM ValidPaths WHERE path = ?1
                 UNION
                 SELECT reference FROM Refs JOIN closure ON referrer = id
             ) SELECT count(*) FROM closure",
            [store],
            |row| row.get(0),
        )
        .ok()?;
    usize::try_from(count).ok().filter(|c| *c > 0)
}

/// The rows of the table of packages of `rpm`, in the place it keeps it now or the one it used.
pub fn rpm(root: &Path) -> Option<usize> {
    let path = [
        "usr/lib/sysimage/rpm/rpmdb.sqlite",
        "var/lib/rpm/rpmdb.sqlite",
    ]
    .iter()
    .map(|p| root.join(p))
    .find(|p| p.is_file())?;
    let count: i64 = open(&path)?
        .query_row("SELECT count(*) FROM Packages", [], |row| row.get(0))
        .ok()?;
    usize::try_from(count).ok()
}
