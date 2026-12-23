//! The real machine: `/proc` and `/sys`, and a descriptor opened on the path.

use std::fs;
use std::path::Path;

use rustix::fs::{CWD, FileType, Mode, OFlags, fstat, major, minor, openat};

use crate::{
    bound::{collect_bounded, read_bounded},
    host::{Dev, Host, HostError, Identity, Kind},
};

/// The mount table of a machine with a thousand mounts is a few hundred KiB.
const MAX_MOUNTINFO: u64 = 1 << 20;
/// A device of this machine that is made of more than this many is not read whole.
const MAX_SLAVES: usize = 64;

pub struct RealHost;

fn dev_of(raw: rustix::fs::Dev) -> Dev {
    Dev::new(major(raw), minor(raw))
}

impl Host for RealHost {
    /// `O_PATH` follows the links (as the open that qemu did) and takes no permission of the file:
    /// the identity is read from the descriptor, not from the name.
    fn identify(&self, path: &str) -> Result<Identity, HostError> {
        let fd = openat(
            CWD,
            path,
            OFlags::PATH.union(OFlags::CLOEXEC),
            Mode::empty(),
        )
        .map_err(|_| HostError)?;
        let stat = fstat(&fd).map_err(|_| HostError)?;
        let kind = match FileType::from_raw_mode(stat.st_mode) {
            FileType::RegularFile => Kind::Regular,
            FileType::BlockDevice => Kind::Block,
            _ => Kind::Other,
        };
        Ok(Identity {
            kind,
            dev: dev_of(stat.st_dev),
            rdev: dev_of(stat.st_rdev),
        })
    }
    fn mountinfo(&self) -> Result<String, HostError> {
        let file = fs::File::open("/proc/self/mountinfo").map_err(|_| HostError)?;
        read_bounded(file, MAX_MOUNTINFO)
    }

    /// A device that is there and has no `slaves` (a partition, a plain disk) is made of nothing.
    fn slaves(&self, dev: Dev) -> Result<Vec<Dev>, HostError> {
        let node = Path::new("/sys/dev/block").join(dev.to_string());
        if !node.is_dir() {
            return Err(HostError);
        }
        let Ok(entries) = fs::read_dir(node.join("slaves")) else {
            return Ok(Vec::new());
        };
        collect_bounded(entries.map(under), MAX_SLAVES)
    }
}

/// The number of the device that an entry of `slaves` is.
fn under(entry: std::io::Result<fs::DirEntry>) -> Result<Dev, HostError> {
    let name = entry.map_err(|_| HostError)?.file_name();
    let number = fs::read_to_string(Path::new("/sys/class/block").join(name).join("dev"))
        .map_err(|_| HostError)?;
    Dev::parse(number.trim()).ok_or(HostError)
}
