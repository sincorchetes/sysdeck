//! A folder of our own for the tests that need files, removed when the test ends.

use std::{
    cell::RefCell,
    ffi::c_void,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    slice,
    sync::atomic::{AtomicUsize, Ordering},
};

thread_local! {
    static FREED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Frees as `free` does, after checking that what is freed was wiped first: a block cannot be read
/// once it is freed, so this is where it has to be looked at. Keeps the size of each block.
#[allow(unsafe_code)]
pub(crate) unsafe fn checked_free(block: *mut c_void, size: usize) {
    // SAFETY: the caller passes a live block of `size` bytes, which is freed just below.
    let bytes = unsafe { slice::from_raw_parts(block.cast::<u8>(), size) };
    assert!(
        bytes.iter().all(|&b| b == 0),
        "a block was freed before it was wiped"
    );
    FREED.with_borrow_mut(|freed| freed.push(size));
    // SAFETY: the block came from `calloc` and is not freed twice.
    unsafe { libc::free(block) };
}

/// How many blocks `checked_free` freed since `forget_frees`.
pub(crate) fn freed() -> usize {
    FREED.with_borrow(Vec::len)
}

/// The sizes of those blocks, in the order they were freed.
pub(crate) fn freed_sizes() -> Vec<usize> {
    FREED.with_borrow(Vec::clone)
}

pub(crate) fn forget_frees() {
    FREED.with_borrow_mut(Vec::clear);
}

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
