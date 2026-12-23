use super::*;

#[test]
fn plain_relative_paths_are_valid() {
    for path in [
        "a",
        "a/b",
        "Documents/report final.txt",
        ".config/x/y",
        "a.b/..c/d..",
        "ñ/日本",
        "line\nbreak",
    ] {
        assert!(is_valid_path(path), "{path:?}");
    }
}

#[test]
fn what_could_leave_the_home_or_cannot_be_a_path_is_not() {
    for path in [
        "",
        "/",
        "/etc/passwd",
        "a/",
        "a//b",
        "//a",
        "..",
        "a/..",
        "../a",
        "a/../b",
        ".",
        "./a",
        "a/./b",
        "a\0b",
        "\0",
    ] {
        assert!(!is_valid_path(path), "{path:?}");
    }
}

#[test]
fn the_length_limit_is_in_bytes_and_exact() {
    let at_the_limit = "a".repeat(MAX_PATH_BYTES);
    assert!(is_valid_path(&at_the_limit));
    assert!(!is_valid_path(&format!("{at_the_limit}a")));
    let two_bytes = "é".repeat(MAX_PATH_BYTES / 2);
    assert_eq!(two_bytes.len(), MAX_PATH_BYTES);
    assert!(is_valid_path(&two_bytes));
    assert!(!is_valid_path(&format!("{two_bytes}é")));
}
