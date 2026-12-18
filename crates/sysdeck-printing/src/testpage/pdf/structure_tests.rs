//! Checks our own output the way a strict reader does: the table of offsets, the stream
//! length, `startxref`, and only ASCII. When `qpdf` or `pdftotext` is on the `PATH` the same
//! file is also given to them; without them those checks are skipped.

use super::*;
use std::{fs, path::PathBuf, process::Command};

fn hostile() -> Page {
    Page {
        title: "Test (page) \\".into(),
        lines: vec![
            (
                "Printer".into(),
                "hp \u{e9}\u{4e2d}\u{1b}]52;c;AA\u{7}) Tj (".into(),
            ),
            ("Long".into(), "x".repeat(1 << 16)),
        ],
    }
}

fn find(file: &[u8], needle: &[u8], from: usize) -> usize {
    from + file[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .unwrap()
}

fn number(bytes: &[u8]) -> usize {
    std::str::from_utf8(bytes).unwrap().trim().parse().unwrap()
}

fn check_structure(file: &[u8]) {
    assert!(file.is_ascii(), "every byte is ASCII");
    assert!(file.starts_with(b"%PDF-1.4\n") && file.ends_with(b"\n%%EOF\n"));
    let tail = find(file, b"startxref\n", 0) + b"startxref\n".len();
    let table = number(&file[tail..find(file, b"\n", tail)]);
    let head = b"xref\n0 7\n0000000000 65535 f \n";
    assert!(file[table..].starts_with(head));
    let first = table + head.len();
    for n in 1..=6 {
        let entry = &file[first + (n - 1) * 20..first + n * 20];
        assert!(
            entry.ends_with(b" 00000 n \n"),
            "20 bytes, a space before the line feed"
        );
        let at = number(&entry[..10]);
        assert!(file[at..].starts_with(format!("{n} 0 obj\n").as_bytes()));
        assert!(find(file, b"endobj\n", at) < table);
    }
    let trailer = first + 6 * 20;
    assert!(file[trailer..].starts_with(b"trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n"));
    let closed = file[..table]
        .windows(7)
        .filter(|w| *w == b"endobj\n")
        .count();
    assert_eq!(closed, 6);
}

fn check_length(file: &[u8]) {
    let key = find(file, b"/Length ", 0) + b"/Length ".len();
    let declared = number(&file[key..find(file, b" ", key)]);
    let from = find(file, b"stream\n", key) + b"stream\n".len();
    let to = find(file, b"endstream", from);
    assert_eq!(to - from, declared);
    assert!(file[to..].starts_with(b"endstream\nendobj\n"));
}

#[test]
fn our_own_output_is_a_well_formed_file_for_plain_and_hostile_pages() {
    let empty = Page {
        title: String::new(),
        lines: vec![],
    };
    for page in [hostile(), empty] {
        let file = render(&page);
        check_structure(&file);
        check_length(&file);
    }
}

fn on_path(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok()
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-printing-pdf-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_real_checker_accepts_the_page_when_one_is_installed() {
    let dir = scratch();
    let path = dir.join("page.pdf");
    fs::write(&path, render(&hostile())).unwrap();
    if on_path("qpdf") {
        let out = Command::new("qpdf")
            .arg("--check")
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    if on_path("pdftotext") {
        let out = Command::new("pdftotext")
            .arg(&path)
            .arg("-")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("Printer"));
    }
    fs::remove_dir_all(dir).unwrap();
}

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../nix/tests/fixtures/test-page.pdf"
);

/// The file the NixOS VM test gives to `qpdf` and `cupsfilter`; set `SYSDECK_WRITE_FIXTURE` to
/// write it again after the writer changes.
#[test]
fn the_file_of_the_vm_test_is_what_the_writer_makes() {
    let page = Page {
        title: "sysdeck test page".into(),
        lines: vec![
            ("Printer".into(), "vm-printer".into()),
            ("Model".into(), "Generic (test) \u{e9}".into()),
        ],
    };
    let file = render(&page);
    if std::env::var_os("SYSDECK_WRITE_FIXTURE").is_some() {
        fs::write(FIXTURE, &file).unwrap();
    }
    assert_eq!(fs::read(FIXTURE).unwrap(), file);
}
