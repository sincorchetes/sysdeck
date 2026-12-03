use std::{fs, path::PathBuf};

use super::*;

fn tree(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-display-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn light(root: &Path, folder: &str, name: &str, files: &[(&str, &str)]) {
    let dir = root.join("sys/class").join(folder).join(name);
    fs::create_dir_all(&dir).unwrap();
    for (file, content) in files {
        fs::write(dir.join(file), content).unwrap();
    }
}

#[test]
fn the_screens_come_first_and_the_keyboard_after() {
    let root = tree("both");
    light(
        &root,
        "leds",
        "asus::kbd_backlight",
        &[("brightness", "1\n"), ("max_brightness", "3\n")],
    );
    light(
        &root,
        "backlight",
        "intel_backlight",
        &[
            ("brightness", "40000\n"),
            ("actual_brightness", "48000\n"),
            ("max_brightness", "96000\n"),
            ("type", "raw\n"),
        ],
    );
    let devices = read(&root);
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].subsystem, Subsystem::Backlight);
    assert_eq!(
        (devices[0].value, devices[0].max),
        (48000, 96000),
        "what it is really at"
    );
    assert_eq!(devices[0].kind, "raw");
    assert_eq!(devices[1].subsystem, Subsystem::Leds);
    assert_eq!((devices[1].value, devices[1].max), (1, 3));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_lights_that_are_not_brightness_are_left_out() {
    let root = tree("leds");
    for name in ["input3::capslock", "platform::micmute", "phy0-led"] {
        light(
            &root,
            "leds",
            name,
            &[("brightness", "0\n"), ("max_brightness", "1\n")],
        );
    }
    assert!(read(&root).is_empty());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_light_with_files_that_are_not_numbers_or_names_that_are_odd_is_left_out() {
    let root = tree("odd");
    light(
        &root,
        "backlight",
        "ok",
        &[("brightness", "5\n"), ("max_brightness", "10\n")],
    );
    light(&root, "backlight", "nomax", &[("brightness", "5\n")]);
    light(
        &root,
        "backlight",
        "garbage",
        &[("brightness", "lots\n"), ("max_brightness", "10\n")],
    );
    light(
        &root,
        "backlight",
        "bad name",
        &[("brightness", "5\n"), ("max_brightness", "10\n")],
    );
    let devices = read(&root);
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "ok");
    assert_eq!(
        devices[0].value, 5,
        "with no actual_brightness the brightness is it"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_value_over_the_maximum_is_brought_down_to_it_and_a_hostile_type_is_cleaned() {
    let root = tree("over");
    light(
        &root,
        "backlight",
        "x",
        &[
            ("brightness", "900\n"),
            ("max_brightness", "100\n"),
            ("type", "ra\u{1b}w\n"),
        ],
    );
    let devices = read(&root);
    assert_eq!(devices[0].value, 100);
    assert!(!devices[0].kind.contains('\u{1b}'));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn only_so_many_lights_are_looked_at_and_a_machine_with_none_has_none() {
    let root = tree("many");
    for n in 0..40 {
        light(
            &root,
            "backlight",
            &format!("bl{n:02}"),
            &[("brightness", "1\n"), ("max_brightness", "2\n")],
        );
    }
    assert_eq!(read(&root).len(), MOST);
    assert!(read(&root.join("nowhere")).is_empty());
    let _ = fs::remove_dir_all(root);
}
