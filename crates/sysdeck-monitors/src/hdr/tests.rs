use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::testing::TempDir;

fn folders(home: &TempDir) -> Folders {
    Folders {
        config: home.path().join("config"),
        session: home.path().join("session"),
    }
}

fn monitor(name: &str, status: Status) -> Monitor {
    Monitor {
        name: name.to_owned(),
        status,
    }
}

const ALL: [Status; 4] = [
    Status::Sdr,
    Status::Hdr,
    Status::Refused(Reason::Test),
    Status::Refused(Reason::Modeset),
];

#[test]
fn every_status_has_its_own_word_and_is_found_by_it() {
    let words: Vec<_> = ALL.into_iter().map(Status::word).collect();
    assert_eq!(words, ["sdr", "hdr", "refused-test", "refused-modeset"]);
    for status in ALL {
        assert_eq!(Status::from_word(status.word()), Some(status));
    }
    assert_eq!(Status::from_word("HDR"), None);
    assert_eq!(Status::from_word("refused"), None);
    assert_eq!(Status::from_word(""), None);
}

#[test]
fn what_is_set_is_read_back_and_nobody_else_can_read_it() {
    let home = TempDir::new();
    let folders = folders(&home);
    let monitors = vec![
        monitor("HDMI-A-1", Status::Hdr),
        monitor("eDP-1", Status::Sdr),
        monitor("DP-2", Status::Refused(Reason::Modeset)),
    ];
    set(&folders, &monitors).unwrap();
    assert_eq!(read(&folders), Report::Monitors(monitors));
    let mode = fs::metadata(folders.hdr()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let folder = fs::metadata(&folders.session).unwrap().permissions().mode();
    assert_eq!(folder & 0o777, 0o700);
}

#[test]
fn without_a_file_it_was_not_asked_for_and_clearing_it_says_so() {
    let home = TempDir::new();
    let folders = folders(&home);
    assert_eq!(read(&folders), Report::NotAsked);
    clear(&folders).unwrap();
    set(&folders, &[monitor("eDP-1", Status::Sdr)]).unwrap();
    assert_ne!(read(&folders), Report::NotAsked);
    clear(&folders).unwrap();
    assert_eq!(read(&folders), Report::NotAsked);
}

#[test]
fn a_file_with_no_monitors_is_not_the_same_as_no_file() {
    let home = TempDir::new();
    let folders = folders(&home);
    set(&folders, &[]).unwrap();
    assert_eq!(read(&folders), Report::Monitors(vec![]));
}

#[test]
fn a_new_file_replaces_the_old_one() {
    let home = TempDir::new();
    let folders = folders(&home);
    set(&folders, &[monitor("A-1", Status::Hdr)]).unwrap();
    set(&folders, &[monitor("B-1", Status::Sdr)]).unwrap();
    assert_eq!(
        read(&folders),
        Report::Monitors(vec![monitor("B-1", Status::Sdr)])
    );
}

#[test]
fn a_name_that_cannot_go_in_a_file_is_left_out() {
    let home = TempDir::new();
    let folders = folders(&home);
    let bad = ["", "two words", "new\nline", &"x".repeat(33), "ü-1", "a/b"];
    let mut monitors: Vec<_> = bad.iter().map(|name| monitor(name, Status::Hdr)).collect();
    monitors.push(monitor("DP-1", Status::Sdr));
    set(&folders, &monitors).unwrap();
    assert_eq!(
        read(&folders),
        Report::Monitors(vec![monitor("DP-1", Status::Sdr)])
    );
    let longest = "x".repeat(32);
    set(&folders, &[monitor(&longest, Status::Hdr)]).unwrap();
    assert_eq!(
        read(&folders),
        Report::Monitors(vec![monitor(&longest, Status::Hdr)])
    );
}

#[test]
fn no_more_monitors_than_the_most_are_kept() {
    let home = TempDir::new();
    let folders = folders(&home);
    let many: Vec<_> = (0..MAX_MONITORS + 5)
        .map(|n| monitor(&format!("D-{n}"), Status::Sdr))
        .collect();
    set(&folders, &many).unwrap();
    let Report::Monitors(read) = read(&folders) else {
        panic!("not read");
    };
    assert_eq!(read.len(), MAX_MONITORS);
    assert_eq!(read.last().map(|m| m.name.as_str()), Some("D-15"));
}

#[test]
fn what_makes_no_sense_is_left_out_and_the_rest_is_kept() {
    let text =
        "# comment\nHDMI-A-1 hdr\nnonsense\nDP-1 loud\nDP-2 sdr extra\nbad/name sdr\n\neDP-1 sdr\n";
    assert_eq!(
        parse(text),
        vec![
            monitor("HDMI-A-1", Status::Hdr),
            monitor("eDP-1", Status::Sdr)
        ]
    );
    assert_eq!(parse(""), vec![]);
    assert_eq!(parse("\n\n   \n"), vec![]);
}

#[test]
fn a_file_that_is_too_long_or_not_text_is_unreadable() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    fs::write(folders.hdr(), "eDP-1 sdr\n".repeat(300)).unwrap();
    assert_eq!(read(&folders), Report::Unreadable);
    fs::write(folders.hdr(), [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(read(&folders), Report::Unreadable);
    fs::write(folders.hdr(), "eDP-1 sdr\n").unwrap();
    assert_eq!(
        read(&folders),
        Report::Monitors(vec![monitor("eDP-1", Status::Sdr)])
    );
}

#[test]
fn a_file_that_just_fits_is_read() {
    let home = TempDir::new();
    let folders = folders(&home);
    fs::create_dir_all(&folders.session).unwrap();
    let line = "eDP-1 sdr\n";
    let mut text = "#".repeat(usize::try_from(LONGEST).unwrap() - line.len() - 1);
    text.push('\n');
    text.push_str(line);
    assert_eq!(u64::try_from(text.len()).unwrap(), LONGEST);
    fs::write(folders.hdr(), &text).unwrap();
    assert_eq!(
        read(&folders),
        Report::Monitors(vec![monitor("eDP-1", Status::Sdr)])
    );
    text.push('#');
    fs::write(folders.hdr(), &text).unwrap();
    assert_eq!(read(&folders), Report::Unreadable);
}
