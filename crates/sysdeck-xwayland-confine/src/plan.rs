//! What the confined satellite may write, worked out from the environment. Nothing here touches a
//! file: `main` makes the folders and asks Landlock.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

/// The folder of the runtime directory that the satellite is given as its own: the sockets of its
/// X display and the keymaps that `xkbcomp` writes go there, and not among the sockets of the session.
pub const PRIVATE: &str = "sysdeck-xwayland";
/// The folders of the cache of Mesa, inside the cache folder: the one of the files and the one of
/// the single database that newer versions use.
const CACHES: [&str; 2] = ["mesa_shader_cache", "mesa_shader_cache_db"];
/// The devices that every card needs: the card and the render nodes, and the buffers that a
/// client and the compositor share; and `/dev/null`, which Landlock does not let a program open
/// for writing unless it is named, and where every program that starts another sends its output.
pub const DEVICES: [&str; 3] = ["/dev/dri", "/dev/udmabuf", "/dev/null"];
/// The sockets by path that the trace found it uses besides the compositor's and its own: the log
/// of the journal and the cache of names (`nscd`; `/var/run` is `/run`). Those of the bus of the
/// session and of the agents are not here: that is what Landlock 9 shuts.
pub const SOCKETS: [&str; 2] = ["/dev/log", "/run/nscd/socket"];
/// The nodes of `/dev` that the proprietary driver of NVIDIA makes: `nvidia0`, `nvidiactl`,
/// `nvidia-uvm`, `nvidia-caps`.
const NVIDIA: &[u8] = b"nvidia";
/// The most nodes of the proprietary driver that are given; a machine has a handful.
pub const MOST_NODES: usize = 64;

/// What the plan reads from the environment of the session.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Environment {
    pub home: Option<OsString>,
    pub runtime: Option<OsString>,
    pub cache_home: Option<OsString>,
    pub mesa_cache: Option<OsString>,
    pub wayland_display: Option<OsString>,
}

impl Environment {
    pub fn from_env() -> Self {
        let get = |name| std::env::var_os(name);
        Self {
            home: get("HOME"),
            runtime: get("XDG_RUNTIME_DIR"),
            cache_home: get("XDG_CACHE_HOME"),
            mesa_cache: get("MESA_SHADER_CACHE_DIR"),
            wayland_display: get("WAYLAND_DISPLAY"),
        }
    }
}

/// Why there is no plan: the session does not say where its runtime directory is, or which socket
/// is the compositor's.
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    NoRuntimeDirectory,
    NoWaylandDisplay,
}

impl fmt::Display for Problem {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Problem::NoRuntimeDirectory => "XDG_RUNTIME_DIR is not set to an absolute path",
            Problem::NoWaylandDisplay => "WAYLAND_DISPLAY does not name a socket",
        })
    }
}

impl std::error::Error for Problem {}

/// The places and the environment of the confined program.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    /// The runtime directory of the session, which the satellite no longer sees.
    pub runtime: PathBuf,
    /// The folder that takes its place.
    pub private: PathBuf,
    /// The socket of the compositor, by its whole path since the runtime directory changes.
    pub wayland: PathBuf,
    /// The folders of the cache of Mesa, where it is known.
    pub caches: Vec<PathBuf>,
}

pub fn plan(environment: &Environment) -> Result<Plan, Problem> {
    let runtime = absolute(environment.runtime.as_deref()).ok_or(Problem::NoRuntimeDirectory)?;
    let wayland = socket(&runtime, environment.wayland_display.as_deref())?;
    let caches = cache_base(environment)
        .map(|base| CACHES.iter().map(|name| base.join(name)).collect())
        .unwrap_or_default();
    Ok(Plan {
        private: runtime.join(PRIVATE),
        runtime,
        wayland,
        caches,
    })
}

fn absolute(path: Option<&OsStr>) -> Option<PathBuf> {
    let path = Path::new(path?);
    path.is_absolute().then(|| path.to_path_buf())
}

/// A whole path stays as it is; a name is looked for in the runtime directory, and it is one name:
/// `..` and folders in it would walk out of there.
fn socket(runtime: &Path, display: Option<&OsStr>) -> Result<PathBuf, Problem> {
    let display = Path::new(display.ok_or(Problem::NoWaylandDisplay)?);
    if display.is_absolute() {
        return Ok(display.to_path_buf());
    }
    let mut parts = display.components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(name)), None) => Ok(runtime.join(name)),
        _ => Err(Problem::NoWaylandDisplay),
    }
}

/// Where Mesa puts its folders, as it looks for it: what it was told, the cache folder of the
/// session, or the one in the home.
fn cache_base(environment: &Environment) -> Option<PathBuf> {
    absolute(environment.mesa_cache.as_deref())
        .or_else(|| absolute(environment.cache_home.as_deref()))
        .or_else(|| absolute(environment.home.as_deref()).map(|home| home.join(".cache")))
}

/// The nodes of `/dev` that the proprietary driver of NVIDIA made, among the `names` found there.
pub fn nvidia_nodes(names: impl IntoIterator<Item = OsString>) -> Vec<PathBuf> {
    names
        .into_iter()
        .filter(|name| name.as_bytes().starts_with(NVIDIA))
        .take(MOST_NODES)
        .map(|name| Path::new("/dev").join(name))
        .collect()
}

/// What to leave: folders to write, devices (written and given `ioctl`), and sockets by path that
/// may be connected (only where the kernel can hold the others back).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub folders: Vec<PathBuf>,
    pub devices: Vec<PathBuf>,
    pub sockets: Vec<PathBuf>,
}

/// The folders, devices and sockets that are there, plus what the user added, which must be
/// there: a path that was asked for and is missing is a mistake to be told, not to be left out.
/// The socket of the compositor and the private folder are always left: without them it does not
/// work at all.
pub fn wanted(
    plan: &Plan,
    nodes: Vec<PathBuf>,
    extra: Wanted,
    exists: impl Fn(&Path) -> bool,
) -> Wanted {
    let devices = DEVICES.iter().map(PathBuf::from).chain(nodes);
    let mut wanted = Wanted {
        folders: std::iter::once(plan.private.clone())
            .chain(plan.caches.iter().filter(|cache| exists(cache)).cloned())
            .collect(),
        devices: devices.filter(|device| exists(device)).collect(),
        sockets: [plan.wayland.clone(), plan.private.clone()]
            .into_iter()
            .chain(
                SOCKETS
                    .iter()
                    .map(PathBuf::from)
                    .filter(|socket| exists(socket)),
            )
            .collect(),
    };
    wanted.folders.extend(extra.folders);
    wanted.devices.extend(extra.devices);
    wanted.sockets.extend(extra.sockets);
    wanted
}

#[cfg(test)]
mod tests;
