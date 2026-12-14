#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::fs;
use std::path::PathBuf;

use std::sync::atomic::{AtomicU32, Ordering};
use sysdeck_color::MAX_FILE_BYTES;

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("sysdeck-wm-tint-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An ICC profile whose only tag is a curve of one channel of two bytes: black to `top`.
fn profile(top: u8) -> Vec<u8> {
    let mut data = b"vcgt".to_vec();
    data.extend([0; 8]);
    for field in [1u16, 2, 1] {
        data.extend(field.to_be_bytes());
    }
    data.extend([0, top]);
    let mut bytes = vec![0; 128];
    bytes[36..40].copy_from_slice(b"acsp");
    bytes.extend(1u32.to_be_bytes());
    bytes.extend(b"vcgt");
    bytes.extend(144u32.to_be_bytes());
    bytes.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
    bytes.extend(data);
    bytes
}

const NIGHT: &str = "night = on\nday = 6500\nwarm = 3000\nfrom = 22:00\nto = 06:00\n";

#[test]
fn with_no_file_nothing_is_changed() {
    let folder = Folder::new();
    let mut tints = Tints::default();
    assert!(!tints.read_again(&folder.0.join("color")));
    assert!(tints.ramp("DP-1", 256, 120).unwrap().is_identity());
}

#[test]
fn the_night_light_warms_the_table_at_night_and_not_by_day() {
    let folder = Folder::new();
    let file = folder.file("color", NIGHT.as_bytes());
    let mut tints = Tints::default();
    assert!(tints.read_again(&file));
    let day = tints.ramp("DP-1", 256, 12 * 60).unwrap();
    let night = tints.ramp("DP-1", 256, 2 * 60).unwrap();
    assert!(day.is_identity());
    assert!(!night.is_identity());
    assert_eq!(night.red[255], u16::MAX);
    assert!(night.blue[255] < night.green[255] && night.green[255] < night.red[255]);
}

#[test]
fn it_says_whether_what_is_wanted_changed() {
    let folder = Folder::new();
    let file = folder.file("color", NIGHT.as_bytes());
    let mut tints = Tints::default();
    assert!(tints.read_again(&file));
    assert!(!tints.read_again(&file));
    folder.file("color", b"night = off\n");
    assert!(tints.read_again(&file));
    fs::remove_file(&file).unwrap();
    assert!(!tints.read_again(&file), "off, as it was");
}

#[test]
fn the_curve_of_a_profile_is_for_its_monitor_alone() {
    let folder = Folder::new();
    let icc = folder.file("screen.icc", &profile(128));
    let text = format!("profile DP-1 = {}\n", icc.display());
    let file = folder.file("color", text.as_bytes());
    let mut tints = Tints::default();
    assert!(tints.read_again(&file));
    let with = tints.ramp("DP-1", 256, 0).unwrap();
    let without = tints.ramp("DP-2", 256, 0).unwrap();
    assert_eq!(with.red[255], 128 * 257);
    assert!(without.is_identity());
}

#[test]
fn a_profile_that_cannot_be_used_is_left_out_and_the_rest_is_kept() {
    let folder = Folder::new();
    let broken = folder.file("broken.icc", b"not a profile");
    let text = format!(
        "{NIGHT}profile DP-1 = {}\nprofile DP-2 = {}\nprofile DP-3 = {}\n",
        broken.display(),
        folder.0.join("missing.icc").display(),
        folder.0.display(),
    );
    let file = folder.file("color", text.as_bytes());
    let mut tints = Tints::default();
    assert!(tints.read_again(&file));
    for monitor in ["DP-1", "DP-2", "DP-3"] {
        assert!(!tints.curves.contains_key(monitor), "{monitor}");
    }
    assert!(!tints.ramp("DP-1", 256, 120).unwrap().is_identity());
}

#[test]
fn what_is_too_big_is_not_read() {
    let folder = Folder::new();
    let big = vec![b'#'; MAX_FILE_BYTES + 1];
    assert!(read_bounded(&folder.file("big", &big), MAX_FILE_BYTES).is_err());
    let exact = vec![b'#'; MAX_FILE_BYTES];
    assert_eq!(
        read_bounded(&folder.file("exact", &exact), MAX_FILE_BYTES)
            .unwrap()
            .len(),
        MAX_FILE_BYTES
    );
    assert!(
        read_bounded(&folder.0, MAX_FILE_BYTES).is_err(),
        "a folder is not a file"
    );
    let mut tints = Tints::default();
    assert!(!tints.read_again(&folder.file("color", &big)));
}

#[test]
fn a_size_the_card_does_not_have_gives_no_table() {
    let tints = Tints::default();
    assert!(tints.ramp("DP-1", 0, 0).is_none());
    assert!(tints.ramp("DP-1", usize::MAX, 0).is_none());
}
