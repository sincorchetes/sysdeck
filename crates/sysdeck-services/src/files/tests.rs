use std::os::unix::fs::PermissionsExt;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-units-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_unit_is_made_in_a_folder_that_is_made_if_missing() {
    let dir = scratch("made");
    let path = UnitDir::at(&dir.join("systemd/user"))
        .write("a.service", "[Unit]\n")
        .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "[Unit]\n");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o644
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_unit_that_exists_is_never_replaced() {
    let dir = scratch("exists");
    let units = UnitDir::at(&dir);
    units.write("a.service", "first").unwrap();
    let error = units.write("a.service", "second").unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(fs::read_to_string(dir.join("a.service")).unwrap(), "first");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_name_that_is_not_one_step_of_plain_characters_is_refused() {
    let dir = scratch("names");
    let units = UnitDir::at(&dir);
    for bad in [
        "",
        "../x.service",
        "a/b.service",
        ".hidden",
        "a b.service",
        "x\n.service",
    ] {
        assert!(units.write(bad, "x").is_err(), "{bad:?}");
    }
    assert!(!dir.exists(), "nothing was made");
}

#[test]
fn a_file_is_looked_for_and_taken_away_by_its_plain_name_only() {
    let dir = scratch("remove");
    let units = UnitDir::at(&dir);
    units.write("a.service", "x").unwrap();
    assert!(units.has("a.service") && !units.has("b.service") && !units.has("../a.service"));
    units.remove("a.service").unwrap();
    assert!(!units.has("a.service"));
    assert!(units.remove("../x").is_err() && units.remove("").is_err());
    let _ = fs::remove_dir_all(dir);
}
