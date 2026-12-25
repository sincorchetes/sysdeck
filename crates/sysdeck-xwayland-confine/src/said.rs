//! The line for the journal about what the satellite was left to do.

/// What it can do and what it cannot, in the words of `say_allowed`. `path_sockets` is whether this
/// kernel holds back the sockets by path (Landlock 9): where it does not, they are all reachable
/// and the line says so, since nothing else in the result would.
pub fn allowed(path_sockets: bool) -> String {
    let sockets = if path_sockets {
        "it can connect to no socket by path but the compositor's, its own, the log and the cache of \
         names (the bus of the session is out of reach)"
    } else {
        "every socket by path, such as the bus of the session, is still open to it: this kernel's \
         Landlock is older than 9"
    };
    format!(
        "it can write only in its own folder, the cache of Mesa and the devices of the card, and \
         it can use no TCP socket, connect to no abstract socket made outside it and signal no \
         process outside it; {sockets}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_the_bus_is_out_of_reach_only_where_it_is() {
        let held = allowed(true);
        assert!(
            held.contains("the bus of the session is out of reach"),
            "{held}"
        );
        assert!(!held.contains("still open"), "{held}");
    }

    #[test]
    fn the_line_does_not_hide_that_an_older_kernel_leaves_the_sockets_open() {
        let open = allowed(false);
        assert!(open.contains("still open to it"), "{open}");
        assert!(open.contains("older than 9"), "{open}");
        assert!(!open.contains("out of reach"), "{open}");
    }

    #[test]
    fn both_lines_say_the_rest_that_both_kernels_hold_back() {
        for line in [allowed(true), allowed(false)] {
            assert!(line.contains("no TCP socket"), "{line}");
            assert!(line.contains("signal no process outside it"), "{line}");
        }
    }
}
