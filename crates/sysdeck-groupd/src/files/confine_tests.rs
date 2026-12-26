//! `Disk::confine` holds the process back for good, so the test runs itself again as a child.

use std::{fs, io::ErrorKind, path::PathBuf, process::Command};

use super::*;

const CHILD: &str = "SYSDECK_GROUPD_TEST_ROOT";
const THIS: &str = "files::confine_tests::the_service_writes_only_the_group_files_and_its_folder";

fn refused(error: io::Error) -> bool {
    error.kind() == ErrorKind::PermissionDenied
}

/// The files are rewritten in place, and the copies are kept and removed in the folder of state;
/// nothing else can be written, made, removed or replaced.
fn child(root: PathBuf) {
    let disk = Disk::under(&root);
    let said = match disk.confine() {
        Ok(said) => said,
        Err(error) => return println!("NO LANDLOCK: {error}"),
    };
    let (group, gshadow) = (root.join("etc/group"), root.join("etc/gshadow"));
    let file = OpenOptions::new().write(true).open(&group).unwrap();
    write_in_place(&file, "short").unwrap();
    assert_eq!(fs::read_to_string(&group).unwrap(), "short");
    write_in_place(&OpenOptions::new().write(true).open(&gshadow).unwrap(), "x").unwrap();
    let copy = root.join(STATE).join("group.old");
    fs::write(&copy, "copy").unwrap();
    fs::remove_file(&copy).unwrap();
    let passwd = root.join("etc/passwd");
    assert!(refused(
        OpenOptions::new().write(true).open(&passwd).unwrap_err()
    ));
    assert!(refused(fs::File::create(root.join("etc/new")).unwrap_err()));
    assert!(refused(fs::remove_file(&group).unwrap_err()));
    assert!(refused(
        fs::rename(&group, root.join("etc/moved")).unwrap_err()
    ));
    assert!(said.contains("only the group files"), "{said}");
    println!("CONFINED");
}

#[test]
fn the_service_writes_only_the_group_files_and_its_folder() {
    if let Some(root) = std::env::var_os(CHILD) {
        return child(PathBuf::from(root));
    }
    let root = std::env::temp_dir().join(format!("sysdeck-groupd-confine-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("etc")).unwrap();
    for name in ["group", "gshadow", "passwd"] {
        fs::write(root.join("etc").join(name), "old text\n").unwrap();
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args([THIS, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, &root)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&root);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let has = fs::read_to_string("/sys/kernel/security/lsm").is_ok_and(|l| l.contains("landlock"));
    // A kernel that has no Landlock is an error: the service does not run without it.
    assert!(
        said.contains(if has { "CONFINED" } else { "NO LANDLOCK" }),
        "{said}"
    );
}
