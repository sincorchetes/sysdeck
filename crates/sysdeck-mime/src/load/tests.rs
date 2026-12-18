use super::*;
use crate::fixtures::{TestDir, loaded};

#[test]
fn every_type_has_its_description_and_what_opens_it() {
    let rows = loaded().rows;
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(
        names,
        ["audio/mpeg", "image/png", "text/html", "text/plain"]
    );
    let audio = &rows[0];
    assert_eq!((audio.default.as_deref(), audio.explicit), (None, false));
    let image = &rows[1];
    assert_eq!(
        (image.default.as_deref(), image.explicit),
        (Some("Viewer"), false)
    );
    let html = &rows[2];
    assert_eq!(html.description, "HTML document");
    assert_eq!(
        (html.default.as_deref(), html.explicit),
        (Some("Browser"), false)
    );
    let plain = &rows[3];
    assert_eq!(plain.description, "");
    assert_eq!(
        (plain.default.as_deref(), plain.explicit),
        (Some("Editor"), true)
    );
}

#[test]
fn the_files_on_a_disk_are_read() {
    let dir = TestDir::new();
    dir.write(
        "config/mimeapps.list",
        "[Default Applications]\ntext/html=editor.desktop\n",
    );
    let loaded = load(&dir.dirs()).unwrap();
    let html = loaded.rows.iter().find(|r| r.name == "text/html").unwrap();
    assert_eq!(html.description, "HTML document");
    assert_eq!(
        (html.default.as_deref(), html.explicit),
        (Some("Editor"), true)
    );
    assert_eq!(loaded.rows.len(), 3);
}

#[test]
fn a_default_that_is_not_installed_shows_nothing_of_it() {
    let dir = TestDir::new();
    dir.write(
        "config/mimeapps.list",
        "[Default Applications]\nimage/png=gone.desktop\n",
    );
    let loaded = load(&dir.dirs()).unwrap();
    let image = loaded.rows.iter().find(|r| r.name == "image/png").unwrap();
    assert_eq!(
        (image.default.as_deref(), image.explicit),
        (Some("Viewer"), false)
    );
}

#[test]
fn a_file_that_cannot_be_used_says_which_and_why() {
    let dir = TestDir::new();
    let dirs = dir.dirs();
    dir.write("config/mimeapps.list", "[Default Applications]\n\0\n");
    let unusable = load(&dirs).unwrap_err();
    assert_eq!(unusable.path, dirs.user_file().display().to_string());
    assert!(unusable.path.ends_with("config/mimeapps.list"));
    assert!(!unusable.why.is_empty());
}
