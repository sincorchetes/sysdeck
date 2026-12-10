use std::path::PathBuf;

use super::*;
use crate::testing::Scratch;

fn entry(lines: &str) -> String {
    format!("[Desktop Entry]\n{lines}\n")
}

fn names(catalog: &Catalog) -> Vec<(&str, &str)> {
    catalog
        .sessions()
        .iter()
        .map(|s| (s.name.as_str(), s.command[0].as_str()))
        .collect()
}

#[test]
fn the_sessions_of_a_folder_are_found_by_name_and_the_first_folder_wins() {
    let scratch = Scratch::new("folders");
    let (first, second) = (scratch.dir("first", 0o755), scratch.dir("second", 0o755));
    scratch.file("first/zeta.desktop", &entry("Name=Zeta\nExec=zeta"), 0o644);
    scratch.file("first/alpha.desktop", &entry("Name=alpha\nExec=a1"), 0o644);
    scratch.file("first/notes.txt", "not a session", 0o644);
    scratch.file("second/alpha.desktop", &entry("Name=Other\nExec=a2"), 0o644);
    scratch.file("second/beta.desktop", &entry("Name=Beta\nExec=b"), 0o644);
    scratch.file("second/broken.desktop", "no group at all", 0o644);

    let missing = scratch.root().join("missing");
    let catalog = Catalog::load(&[first, second, missing], "en", &scratch.trust());

    assert_eq!(
        names(&catalog),
        [("alpha", "a1"), ("Beta", "b"), ("Zeta", "zeta")]
    );
    assert!(
        catalog.rejected().is_empty(),
        "a missing folder is not news"
    );
}

#[test]
fn a_file_longer_than_the_limit_is_read_only_up_to_it() {
    let scratch = Scratch::new("long");
    let dir = scratch.dir("sessions", 0o755);
    let padding = "# x\n".repeat(usize::try_from(MAX_FILE).unwrap());
    scratch.file(
        "sessions/late.desktop",
        &entry(&format!("Name=A\n{padding}Exec=late")),
        0o644,
    );

    let catalog = Catalog::load(&[dir], "en", &scratch.trust());

    assert!(
        catalog.sessions().is_empty(),
        "the command came after the limit"
    );
}

#[test]
fn a_folder_that_others_can_write_offers_nothing_and_is_reported() {
    let scratch = Scratch::new("untrusted-folder");
    let dir = scratch.dir("sessions", 0o777);
    scratch.file("sessions/a.desktop", &entry("Name=A\nExec=a"), 0o644);

    let catalog = Catalog::load(std::slice::from_ref(&dir), "en", &scratch.trust());

    assert!(catalog.sessions().is_empty());
    assert_eq!(catalog.rejected().len(), 1);
    assert_eq!(catalog.rejected()[0].why, Why::WritableByOthers);
}

#[test]
fn a_file_that_others_can_write_is_left_out_and_the_rest_are_offered() {
    let scratch = Scratch::new("untrusted-file");
    let dir = scratch.dir("sessions", 0o755);
    scratch.file("sessions/good.desktop", &entry("Name=Good\nExec=g"), 0o644);
    scratch.file(
        "sessions/planted.desktop",
        &entry("Name=Planted\nExec=p"),
        0o666,
    );

    let catalog = Catalog::load(&[dir], "en", &scratch.trust());

    assert_eq!(names(&catalog), [("Good", "g")]);
    assert_eq!(catalog.rejected().len(), 1);
    assert!(catalog.rejected()[0].path.ends_with("planted.desktop"));
    assert_eq!(catalog.rejected()[0].why, Why::WritableByOthers);
}

#[test]
fn a_file_name_that_cannot_be_an_id_is_never_offered() {
    let scratch = Scratch::new("ids");
    let dir = scratch.dir("sessions", 0o755);
    for name in ["two words", "semi;colon", "caf\u{e9}"] {
        scratch.file(
            &format!("sessions/{name}.desktop"),
            &entry("Name=A\nExec=a"),
            0o644,
        );
    }
    scratch.file(
        "sessions/fine-1.desktop",
        &entry("Name=Fine\nExec=f"),
        0o644,
    );

    let catalog = Catalog::load(&[dir], "en", &scratch.trust());

    assert_eq!(names(&catalog), [("Fine", "f")]);
    assert!(
        catalog.rejected().is_empty(),
        "skipped quietly, not a distrust"
    );
}

#[test]
fn no_more_sessions_than_the_limit_are_offered() {
    let scratch = Scratch::new("many");
    let dir = scratch.dir("sessions", 0o755);
    for i in 0..(MAX_SESSIONS + 10) {
        scratch.file(
            &format!("sessions/s{i:03}.desktop"),
            &entry(&format!("Name=S{i:03}\nExec=x")),
            0o644,
        );
    }

    let catalog = Catalog::load(&[dir], "en", &scratch.trust());

    assert_eq!(catalog.sessions().len(), MAX_SESSIONS);
}

#[test]
fn the_greeter_chooses_by_id_and_is_never_told_the_command() {
    let scratch = Scratch::new("find");
    let dir = scratch.dir("sessions", 0o755);
    scratch.file(
        "sessions/niri.desktop",
        &entry("Name=Niri\nExec=niri-session --x"),
        0o644,
    );

    let catalog = Catalog::load(&[dir], "en", &scratch.trust());

    assert_eq!(
        catalog.find("niri").unwrap().command,
        ["niri-session", "--x"]
    );
    assert!(catalog.find("sway").is_none());
    assert!(catalog.find("../niri").is_none());
    let infos = catalog.infos();
    assert_eq!(infos.len(), 1);
    assert_eq!(
        (infos[0].id.as_str(), infos[0].name.as_str()),
        ("niri", "Niri")
    );
}

#[test]
fn the_default_folders_follow_the_data_folders_and_include_the_one_of_nixos() {
    let nixos = "/run/current-system/sw/share/wayland-sessions";
    let paths = |dirs: &[&str]| dirs.iter().map(PathBuf::from).collect::<Vec<_>>();

    assert_eq!(
        dirs_in(Some("/a:relative:/b".into())),
        paths(&["/a/wayland-sessions", "/b/wayland-sessions", nixos])
    );
    for unset in [None, Some(String::new())] {
        assert_eq!(
            dirs_in(unset),
            paths(&[
                "/usr/local/share/wayland-sessions",
                "/usr/share/wayland-sessions",
                nixos
            ])
        );
    }
    assert!(default_dirs().contains(&PathBuf::from(nixos)));
}

#[test]
fn a_file_just_under_the_limit_is_read_whole() {
    let scratch = Scratch::new("under");
    let dir = scratch.dir("sessions", 0o755);
    // 15 000 bytes of comments before the command.
    let padding = "# x\n".repeat(3750);
    scratch.file(
        "sessions/late.desktop",
        &entry(&format!("Name=A\n{padding}Exec=late")),
        0o644,
    );

    let catalog = Catalog::load(&[dir], "en", &scratch.trust());

    assert_eq!(names(&catalog), [("A", "late")]);
}

#[test]
fn a_program_runs_if_it_is_a_file_or_a_name_found_in_the_path() {
    assert!(runs("/bin/sh"));
    assert!(runs("sh"));
    assert!(!runs("/sysdeck-no-such-program"));
    assert!(!runs("sysdeck-no-such-program"));
}
