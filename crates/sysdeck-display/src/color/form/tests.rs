use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use crossterm::event::KeyCode;

use super::*;

pub(crate) struct Folder(pub PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "sysdeck-display-color-{}-{number}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub(crate) fn file(&self, name: &str, bytes: &[u8]) -> String {
        let path = self.0.join(name);
        fs::write(&path, bytes).unwrap();
        path.display().to_string()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An ICC profile whose only tag is a curve of one channel of two bytes.
pub(crate) fn profile() -> Vec<u8> {
    let mut data = b"vcgt".to_vec();
    data.extend([0; 8]);
    for field in [1u16, 2, 1] {
        data.extend(field.to_be_bytes());
    }
    data.extend([0, 255]);
    let mut bytes = vec![0; 128];
    bytes[36..40].copy_from_slice(b"acsp");
    bytes.extend(1u32.to_be_bytes());
    bytes.extend(b"vcgt");
    bytes.extend(144u32.to_be_bytes());
    bytes.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
    bytes.extend(data);
    bytes
}

pub(crate) fn press(form: &mut OptionForm, keys: &[KeyCode]) {
    for key in keys {
        form.handle_key(*key);
    }
}

pub(crate) fn type_text(form: &mut OptionForm, text: &str) {
    for c in text.chars() {
        form.handle_key(KeyCode::Char(c));
    }
}

fn names() -> Vec<String> {
    vec!["DP-1".into(), "HDMI-A-1".into()]
}

fn wished() -> Wish {
    Wish {
        night: NightLight {
            enabled: true,
            day: Kelvin::new(5700),
            night: Kelvin::new(3300),
            from: 21 * 60 + 15,
            to: 7 * 60,
            transition: 45,
        },
        profiles: vec![Profile {
            monitor: "DP-9".into(),
            path: "/gone.icc".into(),
        }],
    }
}

#[test]
fn an_untouched_form_asks_for_what_the_file_says() {
    for wish in [Wish::default(), wished()] {
        let form = open(&wish, &names());
        assert_eq!(read(&form, &wish, &names()), Ok(wish));
    }
}

#[test]
fn a_temperature_of_its_own_is_offered_in_its_place() {
    assert_eq!(choices(&DAYS, 5700), [6500, 6000, 5700, 5500, 5000]);
    assert_eq!(choices(&WARMS, 3300)[..5], [5000, 4500, 4000, 3500, 3300]);
    assert_eq!(choices(&CHANGES, 45), [15, 30, 45, 60, 90, 120, 180]);
    assert_eq!(choices(&DAYS, 6000), DAYS);
}

#[test]
fn a_list_of_one_keeps_its_order_when_another_is_added() {
    assert_eq!(choices(&[100], 50), [50, 100]);
    assert_eq!(choices(&[100], 150), [100, 150]);
}

#[test]
fn the_profiles_may_be_as_many_as_the_file_keeps_and_not_one_more() {
    let folder = Folder::new();
    let path = folder.file("screen.icc", &profile());
    let others = |count: usize| Wish {
        profiles: (0..count)
            .map(|n| Profile {
                monitor: format!("M{n}"),
                path: "/a.icc".into(),
            })
            .collect(),
        ..Wish::default()
    };
    let wish = others(MAX_PROFILES - 1);
    let asked = read(&with_profile(&path, &wish), &wish, &names()).unwrap();
    assert_eq!(asked.profiles.len(), MAX_PROFILES);
}

#[test]
fn the_rows_are_the_night_light_and_a_profile_for_each_monitor() {
    // Up from the first row goes to the last.
    let rows = |monitors: &[String]| {
        let mut form = open(&Wish::default(), monitors);
        form.handle_key(KeyCode::Up);
        form.focus_row() + 1
    };
    assert_eq!(rows(&[]), FIXED_ROWS);
    assert_eq!(rows(&names()), FIXED_ROWS + 2);
}

#[test]
fn what_is_chosen_comes_back_as_it_was_set() {
    let wish = Wish::default();
    let mut form = open(&wish, &[]);
    // On, one step cooler by day, two steps warmer at night (4000 to 3000), a longer change.
    press(&mut form, &[KeyCode::Right, KeyCode::Down, KeyCode::Right]);
    press(&mut form, &[KeyCode::Down, KeyCode::Right, KeyCode::Right]);
    press(
        &mut form,
        &[KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Right],
    );
    let asked = read(&form, &wish, &[]).unwrap();
    assert!(asked.night.enabled);
    assert_eq!(asked.night.day.get(), 6000);
    assert_eq!(asked.night.night.get(), 3000);
    assert_eq!(asked.night.transition, 90);
}

#[test]
fn a_time_that_is_not_one_is_refused_on_its_row() {
    let wish = Wish::default();
    let mut form = open(&wish, &[]);
    press(&mut form, &[KeyCode::Down, KeyCode::Down, KeyCode::Down]);
    for _ in 0..TIME_BYTES {
        form.handle_key(KeyCode::Backspace);
    }
    type_text(&mut form, "25:00");
    assert_eq!(read(&form, &wish, &[]).unwrap_err().0, FROM);
    for _ in 0..TIME_BYTES {
        form.handle_key(KeyCode::Backspace);
    }
    type_text(&mut form, "6:30");
    assert_eq!(read(&form, &wish, &[]).unwrap().night.from, 6 * 60 + 30);
    press(&mut form, &[KeyCode::Down]);
    for _ in 0..TIME_BYTES {
        form.handle_key(KeyCode::Backspace);
    }
    assert_eq!(read(&form, &wish, &[]).unwrap_err().0, TO);
}

fn with_profile(path: &str, wish: &Wish) -> OptionForm {
    let mut form = open(wish, &names());
    for _ in 0..FIXED_ROWS {
        form.handle_key(KeyCode::Down);
    }
    type_text(&mut form, path);
    form
}

#[test]
fn a_profile_with_a_curve_is_taken_for_its_monitor() {
    let folder = Folder::new();
    let path = folder.file("screen.icc", &profile());
    let wish = wished();
    let asked = read(&with_profile(&path, &wish), &wish, &names()).unwrap();
    let mine = |name: &str| asked.profiles.iter().find(|p| p.monitor == name);
    assert_eq!(mine("DP-1").map(|p| p.path.as_str()), Some(path.as_str()));
    assert!(mine("HDMI-A-1").is_none());
    assert!(
        mine("DP-9").is_some(),
        "the profile of a monitor that is not there is kept"
    );
}

#[test]
fn an_empty_profile_takes_it_away() {
    let wish = Wish {
        profiles: vec![Profile {
            monitor: "DP-1".into(),
            path: "/a.icc".into(),
        }],
        ..Wish::default()
    };
    let mut form = open(&wish, &names());
    for _ in 0..FIXED_ROWS {
        form.handle_key(KeyCode::Down);
    }
    for _ in 0.."/a.icc".len() {
        form.handle_key(KeyCode::Backspace);
    }
    assert!(read(&form, &wish, &names()).unwrap().profiles.is_empty());
}

#[test]
fn a_profile_that_cannot_be_used_is_refused_on_its_row() {
    let folder = Folder::new();
    let wish = Wish::default();
    let without = folder.file("plain.icc", b"not a profile");
    let missing = folder.0.join("missing.icc").display().to_string();
    for path in ["relative.icc", without.as_str(), missing.as_str()] {
        let refused = read(&with_profile(path, &wish), &wish, &names());
        assert_eq!(refused.unwrap_err().0, FIXED_ROWS, "{path}");
    }
}

#[test]
fn a_profile_without_the_curve_is_refused() {
    let folder = Folder::new();
    let mut bytes = profile();
    // The tag is another one: the profile is fine and has nothing for the screen.
    bytes[132..136].copy_from_slice(b"desc");
    let path = folder.file("desc.icc", &bytes);
    let wish = Wish::default();
    let (row, reason) = read(&with_profile(&path, &wish), &wish, &names()).unwrap_err();
    assert_eq!(row, FIXED_ROWS);
    assert_eq!(reason, t!("profile_no_curve"));
}

#[test]
fn there_cannot_be_more_profiles_than_the_file_keeps() {
    let folder = Folder::new();
    let path = folder.file("screen.icc", &profile());
    let wish = Wish {
        profiles: (0..MAX_PROFILES)
            .map(|n| Profile {
                monitor: format!("M{n}"),
                path: "/a.icc".into(),
            })
            .collect(),
        ..Wish::default()
    };
    let (row, reason) = read(&with_profile(&path, &wish), &wish, &names()).unwrap_err();
    assert_eq!(
        (row, reason),
        (FIXED_ROWS, t!("too_many_profiles").into_owned())
    );
}
