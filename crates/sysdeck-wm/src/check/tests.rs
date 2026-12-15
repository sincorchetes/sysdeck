#![allow(clippy::unwrap_used)]

use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

/// A folder of its own in the temporary one, taken away when the test ends, however it ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("sysdeck-wm-check-{}-{number}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn lines(problems: &[Problem]) -> Vec<usize> {
    problems.iter().map(|problem| problem.line).collect()
}

#[test]
fn a_file_is_read_with_the_words_of_its_own_kind() {
    assert!(problems_of("wm.conf", "bind mod+x lock\nexec foot\n").is_empty());
    assert!(problems_of("wm-rules.conf", "app=foot float\n").is_empty());
    assert_eq!(
        lines(&problems_of("wm.conf", "bind mod+x lock\nfly\n")),
        [2]
    );
    assert_eq!(
        lines(&problems_of("wm-rules.conf", "app=foot hover\n")),
        [1]
    );
    assert!(
        !problems_of("wm-rules.conf", "bind mod+x lock\n").is_empty(),
        "a line of wm.conf is no rule"
    );
    assert!(
        !problems_of("wm.conf", "app=foot float\n").is_empty(),
        "a rule is no line of wm.conf"
    );
}

#[test]
fn every_mistake_of_a_file_comes_with_its_line() {
    let text = "bind mod+x teleport\n\nkeyboard repeat 0 0\nexec\n";
    assert_eq!(lines(&problems_of("wm.conf", text)), [1, 3, 4]);
}

#[test]
fn a_file_that_is_not_there_is_nothing_and_one_that_is_fine_or_wrong_is_told() {
    let folder = Folder::new();
    assert!(look(&folder.0.join("wm.conf")).is_none());
    let fine = folder.write("wm.conf", "bind mod+x lock\n");
    assert!(look(&fine).unwrap().unwrap().is_empty());
    let wrong = folder.write("wm.conf", "bind mod+x lock\nnonsense\n");
    assert_eq!(lines(&look(&wrong).unwrap().unwrap()), [2]);
}

#[test]
fn a_file_that_is_too_big_or_not_a_file_is_not_read_and_says_why() {
    let folder = Folder::new();
    let big = folder.write("wm.conf", &"# ".repeat(crate::rules::MOST_BYTES as usize));
    assert!(look(&big).unwrap().is_err());
    let directory = folder.0.join("wm-rules.conf");
    fs::create_dir(&directory).unwrap();
    assert!(look(&directory).unwrap().is_err());
}

#[test]
fn the_exit_code_says_whether_everything_is_fine() {
    let folder = Folder::new();
    let fine = folder.write("a.conf", "bind mod+x lock\n");
    let wrong = folder.write("b.conf", "nonsense\n");
    let code = |files: &[&PathBuf]| run(&files.iter().map(|path| path.into()).collect::<Vec<_>>());
    assert_eq!(code(&[&fine]), ExitCode::SUCCESS);
    assert_eq!(code(&[&fine, &wrong]), ExitCode::FAILURE);
    assert_eq!(code(&[&folder.0.join("missing")]), ExitCode::SUCCESS);
}

#[test]
fn the_file_of_the_policy_is_read_with_its_own_words() {
    assert!(problems_of("wm-policy.conf", "screen-capture off\n").is_empty());
    assert_eq!(
        lines(&problems_of("wm-policy.conf", "screen-capture\n")),
        [1]
    );
    assert!(
        !problems_of("wm-policy.conf", "bind mod+x lock\n").is_empty(),
        "a line of wm.conf is no policy"
    );
}
