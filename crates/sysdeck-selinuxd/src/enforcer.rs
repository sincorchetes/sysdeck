//! How the mode of SELinux is read and set. The D-Bus service only knows this trait, so the kernel
//! can be replaced by a file of the test's own.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    path::PathBuf,
};

use sysdeck_core::security::mac::SELINUX_ENFORCE;

/// Most bytes read from the file: it holds `0` or `1`.
const MAX_BYTES: u64 = 16;

pub trait Enforcer {
    /// Whether SELinux enforces now.
    fn enforcing(&self) -> io::Result<bool>;
    /// Has SELinux enforce, or only log what it would refuse.
    fn set(&self, enforcing: bool) -> io::Result<()>;
}

/// The kernel's `enforce` file of selinuxfs.
pub struct Kernel {
    path: PathBuf,
}

impl Kernel {
    pub fn system() -> Self {
        Self::at(PathBuf::from("/").join(SELINUX_ENFORCE))
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn not_a_file() -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, "not a regular file")
    }
}

impl Enforcer for Kernel {
    fn enforcing(&self) -> io::Result<bool> {
        let file = File::open(&self.path)?;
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
        let mut file = OpenOptions::new().write(true).open(&self.path)?;
        if !file.metadata()?.is_file() {
            return Err(Self::not_a_file());
        }
        file.write_all(if enforcing { b"1" } else { b"0" })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn file(name: &str, text: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("sysdeck-enforce-{name}-{}", std::process::id()));
        fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn the_mode_is_read_and_set() {
        let path = file("rw", "0\n");
        let kernel = Kernel::at(&path);
        assert!(!kernel.enforcing().unwrap());
        kernel.set(true).unwrap();
        assert!(kernel.enforcing().unwrap());
        kernel.set(false).unwrap();
        assert!(!kernel.enforcing().unwrap());
    }

    #[test]
    fn what_is_not_zero_or_one_is_an_error() {
        let kernel = Kernel::at(file("odd", "2"));
        assert_eq!(
            kernel.enforcing().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let kernel = Kernel::at(file("long", &"1".repeat(1000)));
        assert!(kernel.enforcing().is_err());
    }

    #[test]
    fn without_selinux_nothing_is_created() {
        let path =
            std::env::temp_dir().join(format!("sysdeck-enforce-none-{}", std::process::id()));
        let kernel = Kernel::at(&path);
        assert_eq!(
            kernel.enforcing().unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            kernel.set(true).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(!path.exists());
    }

    #[test]
    fn a_folder_is_not_the_file() {
        let kernel = Kernel::at(std::env::temp_dir());
        assert!(kernel.enforcing().is_err());
        assert!(kernel.set(true).is_err());
    }
}
