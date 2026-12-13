use std::process::Command;

use super::*;

#[test]
fn the_first_piece_is_the_file_and_the_others_are_hidden_beside_it() {
    let file = Path::new("/home/a/Videos/sysdeck-2026-12-13_10-00-00.mp4");
    assert_eq!(part_path(file, 0), file);
    assert_eq!(
        part_path(file, 2),
        Path::new("/home/a/Videos/.sysdeck-2026-12-13_10-00-00.part2.mp4")
    );
}

#[test]
fn the_list_has_a_line_for_each_piece_with_the_quotes_escaped() {
    let parts = [PathBuf::from("/a/x.mp4"), PathBuf::from("/a/it's.mp4")];
    assert_eq!(
        list_text(&parts).unwrap(),
        "file '/a/x.mp4'\nfile '/a/it'\\''s.mp4'\n"
    );
}

#[test]
fn a_name_with_a_line_break_or_that_is_not_text_is_refused() {
    assert!(list_text(&[PathBuf::from("/a/x\nfile '/etc/passwd'")]).is_err());
    assert!(list_text(&[PathBuf::from("/a/x\ry")]).is_err());
    let not_text = PathBuf::from(OsStr::from_bytes(b"/a/\xff.mp4"));
    assert!(list_text(&[not_text]).is_err());
}

#[test]
fn the_arguments_join_without_encoding_again_and_never_over_a_file() {
    let words: Vec<String> = join_arguments(Path::new("/l.txt"), Path::new("/j.mp4"))
        .iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let at = |word: &str| words.iter().position(|w| w == word).unwrap();
    assert!(words.contains(&"-n".to_owned()));
    assert_eq!(words[at("-i") + 1], "/l.txt");
    assert_eq!(words[at("-c") + 1], "copy");
    assert_eq!(words.last().map(String::as_str), Some("/j.mp4"));
}

#[test]
fn nothing_or_one_piece_is_left_as_it_is() {
    join(OsStr::new("false"), &[], Duration::from_secs(1)).unwrap();
    join(
        OsStr::new("false"),
        &[PathBuf::from("/nowhere/a.mp4")],
        Duration::from_secs(1),
    )
    .unwrap();
}

/// A folder of the test that goes away with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sysdeck-join-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_piece(file: &Path, seconds: &str) -> bool {
    Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg(format!("testsrc=size=64x32:rate=10:duration={seconds}"))
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-n"])
        .arg(file)
        .status()
        .is_ok_and(|status| status.success())
}

fn seconds_of(file: &Path) -> f64 {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

#[test]
fn the_pieces_become_one_video_as_long_as_all_of_them_and_the_rest_go() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("whole");
    let file = folder.0.join("sysdeck-x.mp4");
    let parts: Vec<PathBuf> = (0..3).map(|n| part_path(&file, n)).collect();
    for part in &parts {
        assert!(make_piece(part, "1"));
    }
    join(OsStr::new("ffmpeg"), &parts, Duration::from_secs(30)).unwrap();
    let seconds = seconds_of(&file);
    assert!((2.5..3.6).contains(&seconds), "{seconds}");
    let left: Vec<_> = fs::read_dir(&folder.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, [OsString::from("sysdeck-x.mp4")]);
}

#[test]
fn if_the_joining_fails_the_pieces_are_kept_and_nothing_else_is_left() {
    let folder = Folder::new("failed");
    let file = folder.0.join("sysdeck-y.mp4");
    let parts = [part_path(&file, 0), part_path(&file, 1)];
    for part in &parts {
        fs::write(part, b"not a video").unwrap();
    }
    let error = join(OsStr::new("false"), &parts, Duration::from_secs(5)).unwrap_err();
    assert!(error.to_string().contains("kept"), "{error}");
    let mut left: Vec<_> = fs::read_dir(&folder.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            OsString::from(".sysdeck-y.part1.mp4"),
            OsString::from("sysdeck-y.mp4")
        ]
    );
}

#[test]
fn a_program_that_does_not_finish_is_ended_and_the_pieces_are_kept() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("slow");
    let file = folder.0.join("sysdeck-z.mp4");
    let parts = [part_path(&file, 0), part_path(&file, 1)];
    for part in &parts {
        fs::write(part, b"x").unwrap();
    }
    let slow = folder.0.join("slow-encoder");
    fs::write(&slow, "#!/bin/sh\nsleep 20\n").unwrap();
    fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
    let started = Instant::now();
    let error = join(slow.as_os_str(), &parts, Duration::from_millis(300)).unwrap_err();
    assert!(error.to_string().contains("did not finish"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(parts.iter().all(|part| part.exists()));
}
