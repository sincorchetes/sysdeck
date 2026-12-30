//! Whether a link may be made.

/// Whether a link, which is in a folder `depth` levels below the one that is written into, points to
/// something inside it, **by its words alone**: not absolute, not empty, no NUL, its `..` only at
/// the start and never more of them than there are folders to leave. What it points to is never
/// looked at, and the link is never followed.
///
/// A `..` after a name is refused (finding A-31 of the audit of 2026-12-29): the name may be
/// another link of the same restore (`a -> .`), which the kernel follows before it climbs, so
/// `a/a/a/../../..` climbs from where `a` leads and not from where its words say. The folders a
/// link is in are real ones that the restore made, so the `..` at the start climb those; and a
/// path that only goes down from there, through links that each stay inside, stays inside.
pub(crate) fn stays_inside(target: &str, depth: usize) -> bool {
    if target.is_empty() || target.starts_with('/') || target.contains('\0') {
        return false;
    }
    let mut level = depth;
    let mut named = false;
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." if named => return false,
            ".." => match level.checked_sub(1) {
                Some(up) => level = up,
                None => return false,
            },
            _ => named = true,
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
        assert!(!stays_inside("sub/../..", 1), "no `..` after a name");
        assert!(!stays_inside("sub/../../..", 1));
    }

    #[test]
    fn a_chain_of_links_that_climbs_from_where_they_lead_is_refused() {
        // `a -> .` is inside; `b -> a/a/a/../../..` would climb from where `a` leads.
        assert!(stays_inside(".", 0));
        assert!(!stays_inside("a/a/a/../../..", 0));
        assert!(!stays_inside("a/../../etc/shadow", 3));
        assert!(!stays_inside("./x/..", 2));
        // Up first, then only down: a relative library link of a system.
        assert!(stays_inside("../lib/libfoo.so.1", 1));
        assert!(stays_inside("./../a/b", 1));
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
