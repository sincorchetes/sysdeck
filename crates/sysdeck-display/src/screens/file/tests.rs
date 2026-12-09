use super::*;
use crate::screens::testing::{TempDir, desk_screen};

#[test]
fn a_confirmed_monitor_is_written_as_niri_reads_it() {
    let folder = TempDir::new();
    let path = folder.path().join("sysdeck/outputs.kdl");
    save(&path, "DP-1", &desk_screen().now).unwrap();
    let expected = "output \"DP-1\" {\n    mode \"2560x1440@143.912\"\n    scale 1\n    \
                    transform \"normal\"\n    position x=0 y=0\n}\n";
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!("{HEADER}{expected}")
    );
}

#[test]
fn saving_replaces_that_monitor_and_keeps_the_others() {
    let folder = TempDir::new();
    let path = folder.path().join("outputs.kdl");
    let mut settings = desk_screen().now;
    save(&path, "DP-1", &settings).unwrap();
    save(&path, "HDMI-A-1", &settings).unwrap();
    settings.on = false;
    save(&path, "DP-1", &settings).unwrap();
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text.matches("output \"DP-1\"").count(), 1);
    assert_eq!(text.matches("output \"HDMI-A-1\"").count(), 1);
    assert_eq!(text.matches("    off").count(), 1);
    assert_eq!(text.matches("// Written by").count(), 1);
}

#[test]
fn a_file_too_big_to_be_ours_is_left_alone() {
    let folder = TempDir::new();
    let path = folder.path().join("outputs.kdl");
    fs::write(&path, "x".repeat(20_000)).unwrap();
    assert!(save(&path, "DP-1", &desk_screen().now).is_err());
    assert_eq!(fs::metadata(path).unwrap().len(), 20_000);
}
