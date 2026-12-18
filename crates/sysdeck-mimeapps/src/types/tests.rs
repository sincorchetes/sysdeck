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

#[test]
fn reads_types_and_globs_from_every_root() {
    let dir = TestDir::new();
    dir.write(
        "sys/mime/types",
        "text/html\n\n  text/plain \nnot a type\n../x\n",
    );
    dir.write(
        "sys/mime/globs2",
        "# comment\n50:text/html:*.html\n50:text/html:*.htm:cs\n50:text/html:*.html\n50:image/png:*.png\nbroken\n50:bad:*.x\n",
    );
    dir.write("home/mime/types", "text/x-mine\n");
    let found = read_types(&dirs_in(&dir));
    let names: Vec<_> = found.keys().cloned().collect();
    assert_eq!(
        names,
        ["image/png", "text/html", "text/plain", "text/x-mine"]
    );
    assert_eq!(found["text/html"].globs, ["*.html", "*.htm"]);
    assert_eq!(found["image/png"].globs, ["*.png"]);
    assert!(found["text/plain"].globs.is_empty());
}

#[test]
fn bounds_on_types_and_globs() {
    let dir = TestDir::new();
    let types: String = (0..MAX_TYPES + 50).map(|n| format!("a/t{n}\n")).collect();
    dir.write("sys/mime/types", &types);
    let globs: String = (0..MAX_GLOBS + 10)
        .map(|n| format!("50:a/t0:*.e{n}\n"))
        .collect();
    dir.write("sys/mime/globs2", &globs);
    let found = read_types(&dirs_in(&dir));
    assert_eq!(found.len(), MAX_TYPES);
    assert_eq!(found["a/t0"].globs.len(), MAX_GLOBS);
}

#[test]
fn hostile_lists_are_skipped() {
    let dir = TestDir::new();
    dir.write_bytes("sys/mime/types", b"text/html\0\n");
    dir.write(
        "sys/mime/globs2",
        &format!(
            "50:a/b:{}\n50:a/c:bad\u{7}glob\n50:a/d:\n",
            "x".repeat(MAX_GLOB + 1)
        ),
    );
    let found = read_types(&dirs_in(&dir));
    assert!(found["a/b"].globs.is_empty());
    assert!(found["a/c"].globs.is_empty());
    assert!(!found.contains_key("text/html"));
    let exact = format!("50:a/e:{}\n", "x".repeat(MAX_GLOB));
    dir.write("sys/mime/globs2", &exact);
    assert_eq!(read_types(&dirs_in(&dir))["a/e"].globs.len(), 1);
}

#[test]
fn description_is_the_plain_comment_unescaped() {
    let dir = TestDir::new();
    let xml = "<?xml version=\"1.0\"?>\n<mime-type type=\"text/html\">\n  <comment>HTML &amp; &lt;stuff&gt; &quot;q&quot; &apos;s&apos;</comment>\n  <comment xml:lang=\"es\">Documento</comment>\n</mime-type>";
    dir.write("sys/mime/text/html.xml", xml);
    let got = description(&dirs_in(&dir), "text/html").unwrap();
    assert_eq!(got, "HTML & <stuff> \"q\" 's'");
}

#[test]
fn description_prefers_the_user_and_refuses_bad_names() {
    let dir = TestDir::new();
    dir.write("sys/mime/a/b.xml", "<comment>System</comment>");
    dir.write("home/mime/a/b.xml", "<comment>Mine</comment>");
    let dirs = dirs_in(&dir);
    assert_eq!(description(&dirs, "a/b").as_deref(), Some("Mine"));
    assert!(description(&dirs, "../b").is_none());
    assert!(description(&dirs, "a/none").is_none());
}

#[test]
fn description_ignores_what_is_malformed() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    for (name, body) in [
        ("a/open", "<comment>never closed"),
        ("a/empty", "<comment>  </comment>"),
        ("a/ctrl", "<comment>bad\u{1b}[0m</comment>"),
        ("a/none", "<mime-type/>"),
    ] {
        dir.write(&format!("sys/mime/{name}.xml"), body);
        assert!(description(&dirs, name).is_none(), "{name}");
    }
    dir.write_bytes("sys/mime/a/nul.xml", b"<comment>a\0b</comment>");
    assert!(description(&dirs, "a/nul").is_none());
    let long = format!("<comment>{}</comment>", "é".repeat(MAX_TEXT + 40));
    dir.write("sys/mime/a/long.xml", &long);
    assert_eq!(
        description(&dirs, "a/long").unwrap().chars().count(),
        MAX_TEXT
    );
}
