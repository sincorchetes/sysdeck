//! `check_file`: what the real reader would keep of a file, told before it is used.

use std::fs;

use super::{tests::Scratch, *};

fn problems_of(text: &str) -> Vec<String> {
    let scratch = Scratch::new();
    let path = scratch.store().path().to_owned();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    check_file(&path)
}

fn says(text: &str, key: &str) {
    let problems = problems_of(text);
    assert!(
        problems.iter().any(|p| p.contains(key)),
        "{text:?} gave {problems:?}"
    );
}

/// One of everything the module of NixOS can render.
const EVERYTHING: &str = r#"
profile = "nord"
ascii_icons = false
auto_power = true
folded = true
disabled = ["dns", "vpn"]
pinned_apps = ["a.desktop", "b.desktop"]

[[power_profiles]]
name = "quiet"
system = "power-save"
usb_autosuspend = true
charge = "limit-80"

[[favorite_apps]]
name = "Blender"
program = "/usr/bin/blender"
args = ["--factory-startup"]
terminal = false

[app_gpu]
"desktop:a.desktop" = "0000:01:00.0"

[session_power]
low_battery = "hibernate"
[session_power.mains]
lid = "nothing"
idle = "suspend"
idle_minutes = 20
[session_power.battery]
lid = "suspend"
dim_minutes = 2

[bar_tray]
overlay_percent = 40
position = "left"

[bar_indicators]
place = "center"
vpn = false

[terminal]
scrollback = 2000

[clipboard]
enabled = true
entries = 100
shown = 15
images = false
pause = false
text_limit_kib = 256
image_limit_mib = 8

[printing]
show_titles = true
"#;

#[test]
fn a_file_with_everything_in_bounds_has_nothing_wrong() {
    assert_eq!(problems_of(EVERYTHING), Vec::<String>::new());
    assert_eq!(problems_of(""), Vec::<String>::new());
    assert_eq!(
        problems_of("disabled = [\"vpn\", \"dns\"]\n"),
        Vec::<String>::new()
    );
}

#[test]
fn a_file_that_is_not_there_or_cannot_be_read_is_a_problem() {
    let scratch = Scratch::new();
    let path = scratch.store().path().to_owned();
    assert!(check_file(&path).join(" ").contains("no such file"));
    fs::create_dir_all(&path).unwrap();
    assert!(check_file(&path).join(" ").contains("regular file"));
}

#[test]
fn a_file_that_cannot_be_understood_is_a_problem_with_the_reason() {
    says("profile = [", "cannot be used");
    says("[bar_tray]\noverlay_percent = 9000\n", "cannot be used");
    says("folded = \"yes\"\n", "cannot be used");
    says(&format!("# {}\n", "x".repeat(MAX_BYTES as usize)), "longer");
}

#[test]
fn each_value_that_the_checks_would_drop_is_named() {
    says("profile = \"NOT AN ID\"\n", "`profile`");
    says(
        "[bar_tray]\noverlay_percent = 10\n",
        "`bar_tray.overlay_percent`",
    );
    says("[terminal]\nscrollback = 99\n", "`terminal.scrollback`");
    says("[clipboard]\nentries = 5\n", "`clipboard.entries`");
    says("disabled = [\"settings\", \"vpn\"]\n", "`disabled`: 1 of 2");
    says("disabled = [\"vpn\", \"vpn\"]\n", "`disabled`: 1 of 2");
    says(
        "pinned_apps = [\"a.desktop\", \"nonsense\"]\n",
        "`pinned_apps`: 1 of 2",
    );
    says(
        "[app_gpu]\n\"desktop:a.desktop\" = \"01:00.0\"\n",
        "`app_gpu.desktop:a.desktop`",
    );
}

#[test]
fn a_key_the_program_has_no_place_for_is_a_problem() {
    says("colour = \"red\"\n", "`colour` is not a key");
    says(
        "[printing]\nshow_title = true\n",
        "`printing.show_title` is not a key",
    );
    says(
        "[terminal]\nscrollbak = 1000\n",
        "`terminal.scrollbak` is not a key",
    );
    says("[nothing]\nat = 1\n", "`nothing`");
}

#[test]
fn every_problem_is_told_not_only_the_first() {
    let problems = problems_of("profile = \"X\"\ncolour = 1\n[terminal]\nscrollback = 99\n");
    assert_eq!(problems.len(), 3, "{problems:?}");
}

#[test]
fn a_problem_of_the_file_is_the_same_the_real_reader_acts_on() {
    for text in [
        EVERYTHING,
        "profile = \"X\"\n",
        "disabled = [\"settings\"]\n",
    ] {
        let problems = problems_of(text);
        let scratch = Scratch::new();
        let store = scratch.store();
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        fs::write(store.path(), text).unwrap();
        let kept = store.load().config;
        let sanitized_away = toml::from_str::<Config>(text).unwrap() != kept;
        assert_eq!(!problems.is_empty(), sanitized_away, "{text}");
    }
}

fn drops(read: &str, kept: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let table = |text: &str| text.parse::<toml::Table>().unwrap();
    super::check::dropped(&table(read), &table(kept), "", &mut problems);
    problems
}

#[test]
fn a_value_that_would_change_is_told_with_both_values() {
    assert_eq!(drops("a = 1\n", "a = 1\n"), Vec::<String>::new());
    assert_eq!(
        drops("a = 1\n", "a = 2\n"),
        ["`a` is 1, which would become 2"]
    );
}

#[test]
fn what_is_empty_and_not_kept_is_nothing_lost() {
    assert_eq!(drops("a = []\n[t]\n", ""), Vec::<String>::new());
    assert_eq!(drops("a = [1]\n", "").len(), 1);
}

#[test]
fn entries_that_are_changed_are_told_but_a_new_order_is_not() {
    assert_eq!(drops("a = [1, 2]\n", "a = [2, 1]\n"), Vec::<String>::new());
    assert_eq!(
        drops("a = [1, 2]\n", "a = [1, 3]\n"),
        ["`a`: an entry would be changed"]
    );
    assert_eq!(
        drops("a = [1, 2]\n", "a = [1]\n"),
        ["`a`: 1 of 2 entries would be dropped"]
    );
}
