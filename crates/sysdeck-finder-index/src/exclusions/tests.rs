use super::*;

#[test]
fn the_places_of_the_home_are_left_out_only_there() {
    for place in FROM_THE_HOME {
        assert!(is_excluded(place, false), "{place}");
    }
    // The same name deeper in the tree is somebody's folder, not the home's cache.
    for deeper in [
        "work/.cache",
        "a/.rustup",
        "docs/.npm",
        "x/.local/share/Trash",
        "y/.cargo/registry",
    ] {
        assert!(!is_excluded(deeper, false), "{deeper}");
    }
    // What only starts like one is not one.
    for near in [
        ".cache2",
        ".cargo",
        ".cargo/registry2",
        ".cargo/bin",
        ".local/share",
        ".local/share/Trashed",
    ] {
        assert!(!is_excluded(near, false), "{near}");
    }
}

#[test]
fn node_modules_is_left_out_wherever_it_is() {
    for path in ["node_modules", "web/node_modules", "a/b/c/node_modules"] {
        assert!(is_excluded(path, false), "{path}");
    }
    for path in [
        "node_modules2",
        "my_node_modules",
        "web/node_modules_old",
        "node_modules/x",
    ] {
        assert!(!is_excluded(path, false), "{path}");
    }
}

#[test]
fn the_objects_of_a_repository_are_left_out_and_the_rest_of_it_is_not() {
    for path in [".git/objects", "src/project/.git/objects", "a/.git/objects"] {
        assert!(is_excluded(path, false), "{path}");
    }
    for path in [
        ".git",
        "a/.git",
        ".git/hooks",
        "a/.git/objects2",
        "a/not.git/objects",
        ".gitx/objects",
        "objects",
    ] {
        assert!(!is_excluded(path, false), "{path}");
    }
}

#[test]
fn target_is_left_out_only_beside_a_manifest() {
    assert!(is_excluded("target", true));
    assert!(is_excluded("project/target", true));
    assert!(!is_excluded("target", false));
    assert!(!is_excluded("project/target", false));
    assert!(!is_excluded("targets", true));
    assert!(!is_excluded("project/target2", true));
}

#[test]
fn an_ordinary_directory_is_not_left_out() {
    for path in [
        "Documents",
        "Documents/work",
        "src",
        ".config",
        ".local/share/applications",
    ] {
        assert!(!is_excluded(path, false), "{path}");
        assert!(!is_excluded(path, true), "{path}");
    }
}
