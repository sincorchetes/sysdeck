use super::*;
use crate::testdir::TestDir;

fn dirs_in(dir: &TestDir) -> Dirs {
    Dirs {
        config_home: dir.path().join("config"),
        config_dirs: vec![],
        data_home: dir.path().join("home"),
        data_dirs: vec![dir.path().join("sys")],
    }
}

fn entry(extra: &str) -> String {
    format!("[Desktop Entry]\nType=Application\nName=Thing\nExec=thing %f\n{extra}")
}

#[test]
fn reads_name_display_and_types() {
    let dir = TestDir::new();
    dir.write(
        "sys/applications/a.desktop",
        &entry("NoDisplay=true\nMimeType=text/html;text/plain;;bad;a/b;c;\nName[es]=Cosa\n"),
    );
    let apps = read_apps(&dirs_in(&dir));
    let app = &apps["a.desktop"];
    assert_eq!(app.name, "Thing");
    assert!(app.no_display);
    assert_eq!(app.mime_types, ["text/html", "text/plain", "a/b"]);
    assert_eq!(app.id, "a.desktop");
}

#[test]
fn defaults_name_to_the_id_and_display_to_true() {
    let dir = TestDir::new();
    dir.write("sys/applications/b.desktop", "[Desktop Entry]\nExec=b\n");
    let apps = read_apps(&dirs_in(&dir));
    assert_eq!(apps["b.desktop"].name, "b");
    assert!(!apps["b.desktop"].no_display);
    assert!(apps["b.desktop"].mime_types.is_empty());
    dir.write(
        "sys/applications/c.desktop",
        "[Desktop Entry]\nName=\x07\nNoDisplay=false\n",
    );
    let apps = read_apps(&dirs_in(&dir));
    assert_eq!(apps["c.desktop"].name, "c");
    assert!(!apps["c.desktop"].no_display);
}

#[test]
fn hidden_and_not_applications_are_left_out() {
    let dir = TestDir::new();
    dir.write("sys/applications/h.desktop", &entry("Hidden=true\n"));
    dir.write(
        "sys/applications/l.desktop",
        "[Desktop Entry]\nType=Link\nName=L\n",
    );
    dir.write(
        "sys/applications/d.desktop",
        "[Desktop Entry]\nType=Directory\n",
    );
    dir.write("sys/applications/ok.desktop", &entry("Hidden=false\n"));
    dir.write("sys/applications/readme.txt", "x");
    let apps = read_apps(&dirs_in(&dir));
    assert_eq!(apps.keys().collect::<Vec<_>>(), ["ok.desktop"]);
}

#[test]
fn the_first_folder_wins_even_when_it_hides_the_id() {
    let dir = TestDir::new();
    dir.write(
        "home/applications/a.desktop",
        &entry("Name=Mine\n").replace("Name=Thing\n", ""),
    );
    dir.write("home/applications/gone.desktop", &entry("Hidden=true\n"));
    dir.write("sys/applications/a.desktop", &entry("Name=Mine\n"));
    dir.write("sys/applications/gone.desktop", &entry(""));
    dir.write("sys/applications/b.desktop", &entry(""));
    let apps = read_apps(&dirs_in(&dir));
    assert_eq!(apps["a.desktop"].name, "Mine");
    assert!(!apps.contains_key("gone.desktop"));
    assert!(apps.contains_key("b.desktop"));
}

#[test]
fn subfolders_make_ids_with_a_dash_and_stop_at_the_depth() {
    let dir = TestDir::new();
    dir.write("sys/applications/kde/org.x.desktop", &entry(""));
    let mut deep = "sys/applications".to_owned();
    for level in 0..=MAX_DEPTH {
        deep.push_str(&format!("/d{level}"));
        dir.write(&format!("{deep}/f{level}.desktop"), &entry(""));
    }
    let apps = read_apps(&dirs_in(&dir));
    assert!(apps.contains_key("kde-org.x.desktop"));
    assert!(apps.contains_key("d0-d1-d2-d3-f3.desktop"));
    assert!(!apps.contains_key("d0-d1-d2-d3-d4-f4.desktop"));
    assert!(apps.contains_key("d0-f0.desktop"));
}

#[test]
fn hostile_files_are_skipped_and_bounded() {
    let dir = TestDir::new();
    dir.write_bytes("sys/applications/nul.desktop", b"[Desktop Entry]\0\n");
    dir.write(
        "sys/applications/big.desktop",
        &"#".repeat(MAX_SMALL_FILE + 1),
    );
    dir.write("sys/applications/bad id.desktop", &entry(""));
    dir.write("sys/applications/semi;colon.desktop", &entry(""));
    let many: String = (0..MAX_TYPES_PER_APP + 5)
        .map(|n| format!("a/t{n};"))
        .collect();
    dir.write(
        "sys/applications/many.desktop",
        &entry(&format!("MimeType={many}\n")),
    );
    let apps = read_apps(&dirs_in(&dir));
    assert_eq!(apps.keys().collect::<Vec<_>>(), ["many.desktop"]);
    assert_eq!(apps["many.desktop"].mime_types.len(), MAX_TYPES_PER_APP);
}

#[test]
fn the_name_is_cleaned_and_cut() {
    let dir = TestDir::new();
    let long = "é".repeat(MAX_TEXT + 10);
    dir.write(
        "sys/applications/n.desktop",
        &entry(&format!("Name=a\u{1b}[b{long}\n")).replace("Name=Thing\n", ""),
    );
    let name = &read_apps(&dirs_in(&dir))["n.desktop"].name;
    assert!(name.starts_with("a[bé"));
    assert_eq!(name.chars().count(), MAX_TEXT);
}

#[test]
fn a_folder_with_too_many_entries_is_cut() {
    let dir = TestDir::new();
    let folder = dir.path().join("sys/applications");
    fs::create_dir_all(&folder).unwrap();
    let mut walk = Walk {
        apps: BTreeMap::new(),
        seen: HashSet::new(),
        budget: 3,
    };
    for n in 0..10 {
        fs::write(folder.join(format!("a{n}.desktop")), entry("")).unwrap();
    }
    walk.folder(&folder, "", 0);
    assert_eq!(walk.apps.len(), 3);
    assert_eq!(walk.budget, 0);
    walk.folder(&folder, "", 0);
    assert_eq!(walk.apps.len(), 3);
}
