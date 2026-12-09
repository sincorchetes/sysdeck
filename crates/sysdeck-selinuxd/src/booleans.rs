//! How the booleans of the policy are read and set. The D-Bus service only knows this trait, so the
//! kernel can be replaced by a folder of the test's own.
//!
//! A boolean is changed the way `setsebool` does it without `-P`: the new value is written to its
//! file, which only makes it *pending*, and then `1` is written to `commit_pending_bools`, which
//! applies **every** pending boolean. So nothing is changed while another one is waiting: it would
//! be committed with this one.

use std::{
    fs::OpenOptions,
    io::{self, Write},
};

use sysdeck_core::security::mac::{Boolean, booleans_in, one, valid_name};

use crate::enforcer::Kernel;

const COMMIT: &str = "commit_pending_bools";
const FOLDER: &str = "booleans";

pub trait Booleans {
    /// The boolean `name` as the policy has it now, and what is waiting to be committed.
    fn boolean(&self, name: &str) -> io::Result<Boolean>;
    /// Whether a boolean other than `name` has a change waiting.
    fn others_pending(&self, name: &str) -> io::Result<bool>;
    /// Has the boolean hold `value` from now on (until the next boot).
    fn set_boolean(&self, name: &str, value: bool) -> io::Result<()>;
}

impl Booleans for Kernel {
    fn boolean(&self, name: &str) -> io::Result<Boolean> {
        if !valid_name(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not the name of a boolean",
            ));
        }
        one(&self.dir.join(FOLDER), name).ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn others_pending(&self, name: &str) -> io::Result<bool> {
        Ok(booleans_in(&self.dir.join(FOLDER))
            .iter()
            .any(|b| b.name != name && b.on != b.pending))
    }

    fn set_boolean(&self, name: &str, value: bool) -> io::Result<()> {
        let before = self.boolean(name)?;
        write_to(&self.dir.join(FOLDER).join(name), value)?;
        write_to(&self.dir.join(COMMIT), true).inspect_err(|_| {
            // Not committed: leave nothing waiting that a later commit would apply.
            let _ = write_to(&self.dir.join(FOLDER).join(name), before.on);
        })
    }
}

/// Writes `1` or `0` to a file that must already be there.
fn write_to(path: &std::path::Path, value: bool) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular file",
        ));
    }
    file.write_all(if value { b"1" } else { b"0" })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::enforcer::tests::selinuxfs;

    /// selinuxfs with a few booleans and the file that commits them.
    fn with_booleans(name: &str, list: &[(&str, &str)]) -> Kernel {
        let dir = selinuxfs(name, "1");
        fs::create_dir(dir.join(FOLDER)).unwrap();
        fs::write(dir.join(COMMIT), "").unwrap();
        for (boolean, text) in list {
            fs::write(dir.join(FOLDER).join(boolean), text).unwrap();
        }
        Kernel::at(dir)
    }

    #[test]
    fn a_boolean_is_read_with_what_waits() {
        let kernel = with_booleans("read", &[("a", "1 1"), ("b", "0 1")]);
        assert!(kernel.boolean("b").unwrap().pending);
        assert!(!kernel.boolean("b").unwrap().on);
        assert!(kernel.others_pending("a").unwrap(), "b waits");
        assert!(!kernel.others_pending("b").unwrap(), "only b waits");
    }

    #[test]
    fn setting_writes_the_value_and_then_commits() {
        let kernel = with_booleans("set", &[("a", "0 0")]);
        kernel.set_boolean("a", true).unwrap();
        assert!(
            fs::read_to_string(kernel.dir.join(FOLDER).join("a"))
                .unwrap()
                .starts_with('1')
        );
        assert_eq!(fs::read_to_string(kernel.dir.join(COMMIT)).unwrap(), "1");
    }

    #[test]
    fn a_failed_commit_leaves_nothing_waiting() {
        let kernel = with_booleans("nocommit", &[("a", "0 0")]);
        fs::remove_file(kernel.dir.join(COMMIT)).unwrap();
        assert!(kernel.set_boolean("a", true).is_err());
        assert!(
            fs::read_to_string(kernel.dir.join(FOLDER).join("a"))
                .unwrap()
                .starts_with('0')
        );
    }

    #[test]
    fn what_is_not_a_boolean_is_refused_and_nothing_is_created() {
        let kernel = with_booleans("none", &[("a", "0 0")]);
        for bad in ["../enforce", "a/../a", "", "missing"] {
            assert!(kernel.set_boolean(bad, true).is_err(), "{bad:?}");
        }
        assert!(!kernel.dir.join(FOLDER).join("missing").exists());
        assert_eq!(fs::read_to_string(kernel.dir.join(COMMIT)).unwrap(), "");
    }
}
