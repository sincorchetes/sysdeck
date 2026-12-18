//! The whole way a panel goes: load, resolve, change, save, load again.

#[path = "../src/testdir.rs"]
mod testdir;

use std::fs;
use std::os::unix::fs::MetadataExt;

use sysdeck_mimeapps::{
    Catalog, Config, Dirs, Error, MimeApps, Section, add_association, description,
    remove_association, save_user, set_default, unset_default,
};
use testdir::TestDir;

const USER: &str =
    "# my choices\n[Default Applications]\ntext/html=old.desktop;\n\n[Custom]\nkeep=me\n";

fn system(dir: &TestDir) -> Dirs {
    dir.write("share/mime/types", "text/html\ntext/plain\nimage/png\n");
    dir.write(
        "share/mime/globs2",
        "50:text/html:*.html\n50:image/png:*.png\n",
    );
    dir.write(
        "share/mime/text/html.xml",
        "<mime-type><comment>HTML document</comment></mime-type>",
    );
    for (id, name, types) in [
        ("old.desktop", "Old", "text/html;"),
        ("fox.desktop", "Fox", "text/html;text/plain;"),
        ("view.desktop", "Viewer", "image/png;"),
    ] {
        let text = format!(
            "[Desktop Entry]\nType=Application\nName={name}\nExec={id}\nMimeType={types}\n"
        );
        dir.write(&format!("share/applications/{id}"), &text);
    }
    Dirs {
        config_home: dir.path().join("config"),
        config_dirs: vec![dir.path().join("etc")],
        data_home: dir.path().join("home"),
        data_dirs: vec![dir.path().join("share")],
    }
}

#[test]
fn change_the_default_and_see_it_after_a_reload() {
    let dir = TestDir::new();
    let dirs = system(&dir);
    dir.write("config/mimeapps.list", USER);
    let catalog = Catalog::load(&dirs);
    let config = Config::load(&dirs).unwrap();
    let before = config.resolve(&catalog, "text/html");
    assert_eq!(before.default.as_deref(), Some("old.desktop"));
    assert_eq!(before.candidates, ["fox.desktop", "old.desktop"]);

    let new = set_default(config.user(), "text/html", "fox.desktop").unwrap();
    save_user(&dirs, config.user(), &new).unwrap();

    let after = Config::load(&dirs).unwrap().resolve(&catalog, "text/html");
    assert_eq!(after.default.as_deref(), Some("fox.desktop"));
    assert!(after.explicit);
    let text = fs::read_to_string(dirs.user_file()).unwrap();
    assert_eq!(
        text,
        "# my choices\n[Default Applications]\ntext/html=fox.desktop;old.desktop;\n\n[Custom]\nkeep=me\n"
    );
    assert_eq!(
        fs::metadata(dirs.user_file()).unwrap().mode() & 0o777,
        0o600
    );
}

#[test]
fn every_operation_through_the_disk() {
    let dir = TestDir::new();
    let dirs = system(&dir);
    let catalog = Catalog::load(&dirs);
    let mut config = Config::load(&dirs).unwrap();
    let steps: [fn(&MimeApps) -> MimeApps; 4] = [
        |a| add_association(a, "image/png", "fox.desktop").unwrap(),
        |a| remove_association(a, "image/png", "view.desktop").unwrap(),
        |a| set_default(a, "image/png", "fox.desktop").unwrap(),
        |a| unset_default(a, "image/png").unwrap(),
    ];
    let expected = [
        vec!["fox.desktop", "view.desktop"],
        vec!["fox.desktop"],
        vec!["fox.desktop"],
        vec!["fox.desktop"],
    ];
    for (step, expected) in steps.iter().zip(expected) {
        let new = step(config.user());
        save_user(&dirs, config.user(), &new).unwrap();
        config = Config::load(&dirs).unwrap();
        assert_eq!(config.user(), &new);
        assert_eq!(config.resolve(&catalog, "image/png").candidates, expected);
    }
    assert!(!config.resolve(&catalog, "image/png").explicit);
}

#[test]
fn the_catalog_lists_types_apps_and_descriptions() {
    let dir = TestDir::new();
    let dirs = system(&dir);
    let catalog = Catalog::load(&dirs);
    let names: Vec<_> = catalog.types().map(|t| t.name.clone()).collect();
    assert_eq!(names, ["image/png", "text/html", "text/plain"]);
    assert_eq!(catalog.mime_type("text/html").unwrap().globs, ["*.html"]);
    assert_eq!(catalog.apps_for("text/plain").count(), 1);
    assert_eq!(
        description(&dirs, "text/html").as_deref(),
        Some("HTML document")
    );
}

#[test]
fn a_concurrent_change_is_refused() {
    let dir = TestDir::new();
    let dirs = system(&dir);
    dir.write("config/mimeapps.list", USER);
    let config = Config::load(&dirs).unwrap();
    dir.write(
        "config/mimeapps.list",
        "[Default Applications]\ntext/html=fox.desktop;\n",
    );
    let new = unset_default(config.user(), "text/html").unwrap();
    assert!(matches!(
        save_user(&dirs, config.user(), &new),
        Err(Error::Changed)
    ));
    assert!(
        fs::read_to_string(dirs.user_file())
            .unwrap()
            .contains("fox.desktop")
    );
}

#[test]
fn hostile_system_files_do_not_stop_the_user() {
    let dir = TestDir::new();
    let dirs = system(&dir);
    dir.write_bytes("etc/mimeapps.list", &[0xff; 100]);
    dir.write_bytes("share/applications/evil.desktop", b"[Desktop Entry]\0");
    dir.write("share/applications/huge.desktop", &"x".repeat(200_000));
    dir.write_bytes("share/mime/types", &vec![b'a'; 5_000_000]);
    let catalog = Catalog::load(&dirs);
    assert_eq!(catalog.apps().count(), 3);
    let config = Config::load(&dirs).unwrap();
    assert!(config.resolve(&catalog, "text/html").default.is_some());
}

#[test]
fn a_thousand_edits_keep_one_group_each() {
    let dir = TestDir::new();
    let dirs = system(&dir);
    let mut apps = MimeApps::default();
    for n in 0..1000 {
        apps = set_default(&apps, &format!("x/t{n}"), "fox.desktop").unwrap();
    }
    save_user(&dirs, &MimeApps::default(), &apps).unwrap();
    let text = fs::read_to_string(dirs.user_file()).unwrap();
    assert_eq!(text.matches("[Default Applications]").count(), 1);
    assert_eq!(MimeApps::parse(&text).unwrap(), apps);
    assert_eq!(apps.list(Section::Default, "x/t999"), ["fox.desktop"]);
}
