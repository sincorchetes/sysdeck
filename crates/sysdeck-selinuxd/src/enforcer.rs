//! How the mode of SELinux is read and set. The D-Bus service only knows this trait, so the kernel
//! can be replaced by a file of the test's own.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    path::PathBuf,
};

const ENFORCE: &str = "enforce";

/// Most bytes read from the file: it holds `0` or `1`.
const MAX_BYTES: u64 = 16;

pub trait Enforcer {
    /// Whether SELinux enforces now.
    fn enforcing(&self) -> io::Result<bool>;
    /// Has SELinux enforce, or only log what it would refuse.
    fn set(&self, enforcing: bool) -> io::Result<()>;
}

/// selinuxfs: the `enforce` file, the folder of the booleans and the file that commits them.
pub struct Kernel {
    pub(crate) dir: PathBuf,
}

impl Kernel {
    pub fn system() -> Self {
        Self::at("/sys/fs/selinux")
    }

    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn not_a_file() -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, "not a regular file")
    }
}

impl Enforcer for Kernel {
    fn enforcing(&self) -> io::Result<bool> {
        let file = File::open(self.dir.join(ENFORCE))?;
        if !file.metadata()?.is_file() {
            return Err(Self::not_a_file());
        }
        let mut text = String::new();
        file.take(MAX_BYTES).read_to_string(&mut text)?;
        match text.trim() {
            "1" => Ok(true),
            "0" => Ok(false),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "not 0 or 1")),
        }
    }

    fn set(&self, enforcing: bool) -> io::Result<()> {
        // Nothing is created: without SELinux there is no file, and that is an error.
        let mut file = OpenOptions::new()
            .write(true)
            .open(self.dir.join(ENFORCE))?;
        if !file.metadata()?.is_file() {
            return Err(Self::not_a_file());
        }
        file.write_all(if enforcing { b"1" } else { b"0" })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use super::*;

    /// A folder like selinuxfs, with the `enforce` file holding `text`.
    pub fn selinuxfs(name: &str, text: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-selinuxfs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(ENFORCE), text).unwrap();
        dir
    }

    fn enforce(dir: &std::path::Path) -> String {
        fs::read_to_string(dir.join(ENFORCE)).unwrap()
    }

    #[test]
    fn the_mode_is_read_and_set() {
        let dir = selinuxfs("rw", "0\n");
        let kernel = Kernel::at(&dir);
        assert!(!kernel.enforcing().unwrap());
        kernel.set(true).unwrap();
        assert!(kernel.enforcing().unwrap());
        assert!(enforce(&dir).starts_with('1'));
        kernel.set(false).unwrap();
        assert!(!kernel.enforcing().unwrap());
    }

    #[test]
    fn what_is_not_zero_or_one_is_an_error() {
        let kernel = Kernel::at(selinuxfs("odd", "2"));
        assert_eq!(
            kernel.enforcing().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let kernel = Kernel::at(selinuxfs("long", &"1".repeat(1000)));
        assert!(kernel.enforcing().is_err());
    }

    #[test]
    fn without_selinux_nothing_is_created() {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-selinuxfs-absent-{}", std::process::id()));
        let kernel = Kernel::at(&dir);
        assert_eq!(
            kernel.enforcing().unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            kernel.set(true).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(!dir.exists());
    }

    #[test]
    fn a_folder_is_not_the_file() {
        let dir = selinuxfs("folder", "1");
        fs::remove_file(dir.join(ENFORCE)).unwrap();
        fs::create_dir(dir.join(ENFORCE)).unwrap();
        let kernel = Kernel::at(&dir);
        assert!(kernel.enforcing().is_err());
        assert!(kernel.set(true).is_err());
    }
}
