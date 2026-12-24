#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn the_names_in_a_folder_are_told_and_a_folder_that_is_not_there_has_none() {
    let folder = std::env::temp_dir().join(format!(
        "sysdeck-xwayland-confine-dev-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    for name in ["nvidia0", "null"] {
        fs::write(folder.join(name), b"").unwrap();
    }
    let mut names: Vec<OsString> = names_in(&folder).collect();
    names.sort();
    let _ = fs::remove_dir_all(&folder);
    assert_eq!(names, [OsString::from("null"), OsString::from("nvidia0")]);
    assert_eq!(names_in(&folder).count(), 0);
}
