//! The EGL vendor of the card: a program that talks to Wayland uses EGL, not GLX.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use super::{tests::Tree, *};

/// A folder with these vendor files in it (empty: only that they are there counts).
struct Vendors(PathBuf);

impl Vendors {
    fn new(folder: &str, files: &[&str]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir()
            .join(format!(
                "sysdeck-egl-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ))
            .join(folder);
        fs::create_dir_all(&dir).unwrap();
        for file in files {
            fs::write(dir.join(file), "{}").unwrap();
        }
        Self(dir)
    }

    fn root(&self) -> &Path {
        self.0.parent().unwrap()
    }
}

impl Drop for Vendors {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.root());
    }
}

const BOTH_FILES: [&str; 2] = ["10_nvidia.json", "50_mesa.json"];

fn with_amd_on_amdgpu() -> Tree {
    let tree = Tree::desktop();
    let amd = tree.0.join("bus/pci/devices/0000:73:00.0");
    fs::remove_file(amd.join("driver")).unwrap();
    std::os::unix::fs::symlink("../../../bus/pci/drivers/amdgpu", amd.join("driver")).unwrap();
    tree
}

fn egl(vars: &[String]) -> Vec<&str> {
    vars.iter()
        .filter(|v| v.starts_with("__EGL_VENDOR_LIBRARY_FILENAMES="))
        .map(String::as_str)
        .collect()
}

#[test]
fn nvidia_is_named_to_egl_by_its_vendor_file() {
    let vendors = Vendors::new("egl_vendor.d", &BOTH_FILES);
    let vars = environment_for(
        &Tree::desktop().0,
        std::slice::from_ref(&vendors.0),
        "0000:01:00.0",
    )
    .unwrap();
    let want = format!(
        "__EGL_VENDOR_LIBRARY_FILENAMES={}/10_nvidia.json",
        vendors.0.display()
    );
    assert_eq!(egl(&vars), [want.as_str()]);
    assert!(
        vars.contains(&"__GLX_VENDOR_LIBRARY_NAME=nvidia".to_owned()),
        "as before"
    );
}

#[test]
fn a_mesa_card_beside_nvidia_is_named_to_egl_by_the_mesa_file() {
    let vendors = Vendors::new("egl_vendor.d", &BOTH_FILES);
    let vars = environment_for(
        &with_amd_on_amdgpu().0,
        std::slice::from_ref(&vendors.0),
        "0000:73:00.0",
    )
    .unwrap();
    let want = format!(
        "__EGL_VENDOR_LIBRARY_FILENAMES={}/50_mesa.json",
        vendors.0.display()
    );
    assert_eq!(egl(&vars), [want.as_str()]);
    assert_eq!(vars[0], "DRI_PRIME=pci-0000_73_00_0");
    assert_eq!(vars[1], "__GLX_VENDOR_LIBRARY_NAME=mesa");
}

#[test]
fn without_nvidia_a_mesa_card_needs_no_vendor_to_be_named() {
    let vendors = Vendors::new("egl_vendor.d", &BOTH_FILES);
    let tree = Tree::new();
    tree.device("0000:00:02.0", "0x030000", "0x8086", "xe", true);
    tree.device("0000:03:00.0", "0x038000", "0x1002", "amdgpu", false);
    let vars = environment_for(&tree.0, std::slice::from_ref(&vendors.0), "0000:03:00.0").unwrap();
    assert_eq!(vars, ["DRI_PRIME=pci-0000_03_00_0"]);
}

#[test]
fn a_vendor_file_that_is_not_there_is_not_named() {
    let empty = Vendors::new("egl_vendor.d", &[]);
    let only_nvidia = Vendors::new("egl_vendor.d", &["10_nvidia.json"]);
    let tree = with_amd_on_amdgpu();
    let missing = PathBuf::from("/nonexistent/egl_vendor.d");
    for dirs in [vec![], vec![missing.clone()], vec![empty.0.clone()]] {
        let vars = environment_for(&tree.0, &dirs, "0000:73:00.0").unwrap();
        assert!(egl(&vars).is_empty(), "{dirs:?}");
        let nvidia = environment_for(&tree.0, &dirs, "0000:01:00.0").unwrap();
        assert!(egl(&nvidia).is_empty());
    }
    let vars = environment_for(
        &tree.0,
        std::slice::from_ref(&only_nvidia.0),
        "0000:73:00.0",
    )
    .unwrap();
    assert!(egl(&vars).is_empty(), "no Mesa file, nothing to name");
}

#[test]
fn the_first_folder_that_has_the_file_is_the_one() {
    let first = Vendors::new("egl_vendor.d", &BOTH_FILES);
    let second = Vendors::new("egl_vendor.d", &BOTH_FILES);
    let vars = environment_for(
        &Tree::desktop().0,
        &[
            PathBuf::from("/nonexistent"),
            first.0.clone(),
            second.0.clone(),
        ],
        "0000:01:00.0",
    )
    .unwrap();
    assert!(egl(&vars)[0].contains(&first.0.display().to_string()));
}

#[test]
fn a_path_that_could_not_be_written_unquoted_is_not_used() {
    for folder in ["a b", "a;b", "a$b", "a'b", "ñ"] {
        let vendors = Vendors::new(folder, &BOTH_FILES);
        let vars = environment_for(
            &Tree::desktop().0,
            std::slice::from_ref(&vendors.0),
            "0000:01:00.0",
        )
        .unwrap();
        assert!(egl(&vars).is_empty(), "{folder:?}");
    }
}

#[test]
fn what_is_made_is_safe_to_write_in_front_of_a_command() {
    let vendors = Vendors::new("egl_vendor.d", &BOTH_FILES);
    let vars = environment_for(
        &Tree::desktop().0,
        std::slice::from_ref(&vendors.0),
        "0000:01:00.0",
    )
    .unwrap();
    let prefix = shell_prefix(&vars).expect("a prefix");
    assert!(
        prefix.contains("__EGL_VENDOR_LIBRARY_FILENAMES=/"),
        "{prefix}"
    );
    assert!(prefix.ends_with("10_nvidia.json "));
    assert_eq!(prefix.matches('=').count(), vars.len());
}

#[test]
fn the_folders_of_the_machine_are_absolute_and_nixos_comes_first() {
    let dirs = egl_vendor_dirs();
    assert!(dirs[0].ends_with("opengl-driver/share/glvnd/egl_vendor.d"));
    assert!(dirs.iter().all(|d| d.is_absolute()));
    assert!(
        dirs.iter()
            .any(|d| d == Path::new("/usr/share/glvnd/egl_vendor.d"))
    );
}
