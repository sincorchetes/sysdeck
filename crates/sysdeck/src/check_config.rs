//! `sysdeck --check-config FILE`: loads a `config.toml` with the reader of the program itself and
//! tells what it would not keep, with no screen. For a build that renders the file (the NixOS
//! module) or a person who writes it by hand. The rules are those of `sysdeck_core::config`.

use std::{
    io::{self, Write},
    path::Path,
};

use sysdeck_core::config::check_file;

const USAGE: &str = "usage: sysdeck --check-config FILE";

/// What to exit with if the command line asks for the check, or nothing if it does not.
pub fn requested(arguments: &[String]) -> Option<i32> {
    match arguments {
        [flag, file] if flag == "--check-config" => {
            Some(run(Path::new(file), &mut io::stdout(), &mut io::stderr()))
        }
        [flag] if flag == "--check-config" => {
            let _ = writeln!(io::stderr(), "{USAGE}");
            Some(2)
        }
        _ => None,
    }
}

/// Checks `path`: 0 and a line on `out` if every value would be kept, else 1 and a line on `err`
/// for each problem.
pub fn run(path: &Path, out: &mut impl Write, err: &mut impl Write) -> i32 {
    let name = path.display();
    let problems = check_file(path);
    if problems.is_empty() {
        let _ = writeln!(out, "{name}: ok");
        return 0;
    }
    for problem in problems {
        let _ = writeln!(err, "{name}: {problem}");
    }
    1
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicU32, Ordering},
    };

    use super::*;

    fn checked(text: Option<&str>) -> (i32, String, String) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-check-config-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        if let Some(text) = text {
            fs::write(&path, text).unwrap();
        }
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(&path, &mut out, &mut err);
        let _ = fs::remove_dir_all(&dir);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn a_file_that_is_all_kept_says_ok_and_exits_zero() {
        let (code, out, err) = checked(Some("profile = \"nord\"\n"));
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.ends_with(": ok\n"), "{out}");
    }

    #[test]
    fn a_value_that_would_be_dropped_exits_non_zero_and_names_it() {
        let (code, out, err) = checked(Some("[terminal]\nscrollback = 99\n"));
        assert_eq!((code, out.as_str()), (1, ""));
        assert!(err.contains("`terminal.scrollback`"), "{err}");
    }

    #[test]
    fn every_problem_has_its_own_line_with_the_file() {
        let (code, _, err) = checked(Some("profile = \"X\"\ncolour = 1\n"));
        assert_eq!(code, 1);
        assert_eq!(err.lines().count(), 2, "{err}");
        assert!(
            err.lines().all(|line| line.contains("config.toml: ")),
            "{err}"
        );
    }

    #[test]
    fn a_file_that_is_not_there_exits_non_zero() {
        let (code, _, err) = checked(None);
        assert_eq!(code, 1);
        assert!(err.contains("no such file"), "{err}");
    }

    #[test]
    fn only_the_flag_with_one_file_asks_for_the_check() {
        let args = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert_eq!(requested(&args(&[])), None);
        assert_eq!(requested(&args(&["--terminal"])), None);
        assert_eq!(requested(&args(&["--panel", "wifi"])), None);
        assert_eq!(requested(&args(&["--check-config"])), Some(2));
        assert_eq!(
            requested(&args(&["--check-config", "/nonexistent/x"])),
            Some(1)
        );
        assert_eq!(requested(&args(&["--check-config", "a", "b"])), None);
    }
}
