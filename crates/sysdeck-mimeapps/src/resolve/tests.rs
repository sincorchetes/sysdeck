use super::*;
use crate::apps::App;
use crate::testdir::TestDir;

fn app(id: &str, types: &[&str]) -> App {
    App {
        id: id.to_owned(),
        name: id.to_owned(),
        no_display: false,
        mime_types: types.iter().map(|t| t.to_string()).collect(),
    }
}

fn catalog() -> Catalog {
    Catalog::from_parts(
        [],
        [
            app("a.desktop", &["t/x"]),
            app("b.desktop", &["t/x"]),
            app("c.desktop", &["t/y"]),
            app("d.desktop", &["t/x"]),
        ],
    )
}

fn list(text: &str) -> MimeApps {
    MimeApps::parse(text).unwrap()
}

#[test]
fn with_no_choice_the_first_candidate_is_the_default_but_not_explicit() {
    let got = Config::default().resolve(&catalog(), "t/x");
    assert_eq!(got.candidates, ["a.desktop", "b.desktop", "d.desktop"]);
    assert_eq!(got.default.as_deref(), Some("a.desktop"));
    assert!(!got.explicit);
}

#[test]
fn nothing_opens_it() {
    let got = Config::default().resolve(&catalog(), "t/none");
    assert_eq!(got, Resolution::default());
}

#[test]
fn the_user_default_wins_over_the_system_default() {
    let user = list("[Default Applications]\nt/x=b.desktop;\n");
    let system = list("[Default Applications]\nt/x=d.desktop;\n");
    let got = Config::new(user, vec![system]).resolve(&catalog(), "t/x");
    assert_eq!(got.default.as_deref(), Some("b.desktop"));
    assert!(got.explicit);
}

#[test]
fn a_default_that_is_not_installed_is_skipped() {
    let user = list("[Default Applications]\nt/x=gone.desktop;d.desktop;\n");
    let system = list("[Default Applications]\nt/x=b.desktop;\n");
    let got = Config::new(user, vec![system]).resolve(&catalog(), "t/x");
    assert_eq!(got.default.as_deref(), Some("d.desktop"));
    let user = list("[Default Applications]\nt/x=gone.desktop;\n");
    let system = list("[Default Applications]\nt/x=b.desktop;\n");
    let got = Config::new(user, vec![system]).resolve(&catalog(), "t/x");
    assert_eq!(got.default.as_deref(), Some("b.desktop"));
}

#[test]
fn a_default_need_not_declare_the_type() {
    let user = list("[Default Applications]\nt/x=c.desktop;\n");
    let got = Config::new(user, vec![]).resolve(&catalog(), "t/x");
    assert_eq!(got.default.as_deref(), Some("c.desktop"));
    assert!(!got.candidates.contains(&"c.desktop".to_owned()));
}

#[test]
fn added_come_first_in_the_order_of_the_files_then_the_desktop_files() {
    let user = list("[Added Associations]\nt/x=d.desktop;c.desktop;gone.desktop;\n");
    let system = list("[Added Associations]\nt/x=b.desktop;d.desktop;\n");
    let got = Config::new(user, vec![system]).resolve(&catalog(), "t/x");
    assert_eq!(
        got.candidates,
        ["d.desktop", "c.desktop", "b.desktop", "a.desktop"]
    );
    assert_eq!(got.default.as_deref(), Some("d.desktop"));
}

#[test]
fn removed_hides_from_its_file_and_the_ones_below_but_not_above() {
    let user = list("[Removed Associations]\nt/x=a.desktop;\n");
    let system = list(
        "[Added Associations]\nt/x=a.desktop;b.desktop;\n[Removed Associations]\nt/x=b.desktop;\n",
    );
    let got = Config::new(user, vec![system]).resolve(&catalog(), "t/x");
    assert_eq!(got.candidates, ["d.desktop"]);
    let user = list("[Added Associations]\nt/x=b.desktop;\n");
    let system = list("[Removed Associations]\nt/x=b.desktop;\n");
    let got = Config::new(user, vec![system]).resolve(&catalog(), "t/x");
    assert_eq!(got.candidates, ["b.desktop", "a.desktop", "d.desktop"]);
}

#[test]
fn the_user_can_remove_a_system_association_on_the_same_file_that_adds_it() {
    let user =
        list("[Added Associations]\nt/x=a.desktop;\n[Removed Associations]\nt/x=a.desktop;\n");
    let got = Config::new(user, vec![]).resolve(&catalog(), "t/x");
    assert_eq!(got.candidates, ["b.desktop", "d.desktop"]);
}

#[test]
fn user_and_with_user() {
    let config = Config::new(list("[Other]\n"), vec![]);
    assert_eq!(config.user(), &list("[Other]\n"));
    let changed = config.with_user(list("[Another]\n"));
    assert_eq!(changed.user(), &list("[Another]\n"));
}

fn dirs_in(dir: &TestDir) -> Dirs {
    Dirs {
        config_home: dir.path().join("cfg"),
        config_dirs: vec![dir.path().join("etc")],
        data_home: dir.path().join("home"),
        data_dirs: vec![dir.path().join("sys")],
    }
}

#[test]
fn load_reads_the_files_in_the_order_of_the_spec() {
    let dir = TestDir::new();
    dir.write(
        "cfg/mimeapps.list",
        "[Default Applications]\nt/x=u.desktop;\n",
    );
    dir.write(
        "etc/mimeapps.list",
        "[Default Applications]\nt/x=etc.desktop;\n",
    );
    dir.write(
        "home/applications/mimeapps.list",
        "[Default Applications]\nt/x=home.desktop;\n",
    );
    dir.write(
        "sys/applications/mimeapps.list",
        "[Default Applications]\nt/x=sys.desktop;\n",
    );
    let config = Config::load(&dirs_in(&dir)).unwrap();
    assert_eq!(config.user().list(Section::Default, "t/x"), ["u.desktop"]);
    let order: Vec<_> = config
        .system
        .iter()
        .map(|file| file.list(Section::Default, "t/x")[0].clone())
        .collect();
    assert_eq!(order, ["etc.desktop", "home.desktop", "sys.desktop"]);
}

#[test]
fn load_skips_a_bad_system_file_but_not_a_bad_user_file() {
    let dir = TestDir::new();
    dir.write_bytes("etc/mimeapps.list", b"\0");
    dir.write(
        "sys/applications/mimeapps.list",
        "[Default Applications]\nt/x=sys.desktop;\n",
    );
    let config = Config::load(&dirs_in(&dir)).unwrap();
    assert_eq!(config.system.len(), 1);
    dir.write_bytes("cfg/mimeapps.list", b"\0");
    assert!(Config::load(&dirs_in(&dir)).is_err());
}
