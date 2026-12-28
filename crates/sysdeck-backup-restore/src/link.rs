//! Whether a link may be made.

/// Whether a link, which is in a folder `depth` levels below the one that is written into, points to
/// something inside it, **by its words alone**: not absolute, not empty, no NUL, and never more `..`
/// than there are folders to leave. What it points to is never looked at, and the link is never
/// followed, so a link to another link is no more than the words of the first.
pub(crate) fn stays_inside(target: &str, depth: usize) -> bool {
    if target.is_empty() || target.starts_with('/') || target.contains('\0') {
        return false;
    }
    let mut level = depth;
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => match level.checked_sub(1) {
                Some(up) => level = up,
                None => return false,
            },
            // A level that cannot be counted is not one that is known to stay inside.
            _ => match level.checked_add(1) {
                Some(down) => level = down,
                None => return false,
            },
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::stays_inside;

    #[test]
    fn a_link_may_go_up_only_as_far_as_the_folder_that_is_written_into() {
        // In a folder two levels down: `..` twice is the root, a third is out.
        assert!(stays_inside("../..", 2));
        assert!(stays_inside("../../x", 2));
        assert!(!stays_inside("../../..", 2));
        assert!(!stays_inside("../../../x", 2));
        assert!(stays_inside("..", 1));
        assert!(!stays_inside("..", 0));
        assert!(
            stays_inside("sub/../..", 1),
            "down, and up twice, is the root"
        );
        assert!(!stays_inside("sub/../../..", 1));
    }

    #[test]
    fn a_link_that_is_absolute_empty_or_has_a_nul_is_never_made() {
        for target in ["/etc/shadow", "/", "", "a\0b", "/a/../b"] {
            assert!(!stays_inside(target, 3), "{target:?}");
        }
    }

    #[test]
    fn dots_and_empty_parts_count_for_nothing() {
        assert!(!stays_inside("./..", 0), "a dot is not a level to climb");
        assert!(!stays_inside("a/.//../..", 0), "nor is an empty part");
        assert!(stays_inside("./a//b/./c", 0));
        assert!(stays_inside("a/b/", 0));
        assert!(stays_inside(".", 0));
    }
}
