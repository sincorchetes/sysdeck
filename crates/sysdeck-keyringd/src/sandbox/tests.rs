use std::{fs, io::ErrorKind, path::PathBuf, process::Command};

use super::*;

const CHILD: &str = "SYSDECK_SANDBOX_TEST_FOLDER";
const THIS: &str = "sandbox::tests::a_confined_process_writes_only_in_its_folder";

/// What the child does: confines itself to `a` and tries `a`, `b` and reading `b`.
fn child(root: PathBuf) {
    let (a, b) = (root.join("a"), root.join("b"));
    match confine(&a) {
        Ok(Confined::Not) => return println!("SKIPPED"),
        Ok(_) => {}
        Err(error) => panic!("{error}"),
    }
    fs::write(a.join("x"), b"in").unwrap();
    fs::create_dir(a.join("d")).unwrap();
    fs::remove_file(a.join("x")).unwrap();
    let refused = |error: std::io::Error| error.kind() == ErrorKind::PermissionDenied;
    assert!(refused(fs::write(b.join("y"), b"out").unwrap_err()));
    assert!(refused(fs::create_dir(b.join("d")).unwrap_err()));
    assert!(refused(fs::remove_file(b.join("keep")).unwrap_err()));
    assert!(refused(fs::File::create(b.join("keep")).unwrap_err()));
    assert_eq!(fs::read(b.join("keep")).unwrap(), b"kept");
    println!("CONFINED");
}

/// Confining changes the process for good, so the test runs itself again as the child.
#[test]
fn a_confined_process_writes_only_in_its_folder() {
    if let Some(root) = std::env::var_os(CHILD) {
        return child(PathBuf::from(root));
    }
    let root = std::env::temp_dir().join(format!("sysdeck-sandbox-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("a")).unwrap();
    fs::create_dir_all(root.join("b")).unwrap();
    fs::write(root.join("b/keep"), b"kept").unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([THIS, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, &root)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&root);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // A kernel that has Landlock must have confined it; one that has none may skip.
    let has = std::fs::read_to_string("/sys/kernel/security/lsm")
        .is_ok_and(|list| list.contains("landlock"));
    let expected = if has { "CONFINED" } else { "SKIPPED" };
    assert!(said.contains(expected), "{said}");
}

#[test]
fn a_folder_that_is_not_there_is_an_error_and_nothing_is_confined() {
    let gone = std::env::temp_dir().join("sysdeck-sandbox-not-there");
    assert!(confine(&gone).is_err());
}

#[test]
fn the_journal_says_how_far_it_went() {
    assert_eq!(
        say(&Ok(Confined::Fully)),
        "it can write only in the folder of the vault"
    );
    assert!(say(&Ok(Confined::Partly)).ends_with("as far as this kernel's Landlock goes"));
    assert!(say(&Ok(Confined::Not)).starts_with("this kernel has no Landlock"));
    let error = confine(&std::env::temp_dir().join("sysdeck-sandbox-not-there")).unwrap_err();
    assert!(say(&Err(error)).starts_with("it could not confine itself ("));
}
