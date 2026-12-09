//! A folder of our own for the tests that need files, removed when the test ends.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

/// The PAM module of the tests, in C (see the comment at its top).
const TEST_MODULE: &str = include_str!("pam_test_module.c");

pub(crate) struct Scratch {
    root: PathBuf,
}

impl Scratch {
    pub(crate) fn new(label: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "sysdeck-pam-{}-{}-{label}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// A file with exactly this mode.
    pub(crate) fn write(&self, name: &str, content: &str, mode: u32) -> PathBuf {
        let path = self.root.join(name);
        fs::write(&path, content).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }
}

/// Compiles the PAM module of the tests with `cc` against the real `libpam`, and gives the path
/// of the shared object. A build that fails fails the test with what the compiler said.
pub(crate) fn build_module(scratch: &Scratch) -> PathBuf {
    let source = scratch.write("pam_sysdeck_test.c", TEST_MODULE, 0o644);
    let object = scratch.root().join("pam_sysdeck_test.so");
    let output = Command::new("cc")
        .args(["-shared", "-fPIC", "-Wall", "-o"])
        .arg(&object)
        .arg(&source)
        .arg("-lpam")
        .output()
        .expect("`cc` is needed to build the PAM module of the tests");
    assert!(
        output.status.success(),
        "the PAM module of the tests did not build:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    object
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
