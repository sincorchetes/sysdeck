//! Whether a program runs inside the Terminal panel of a sysdeck. That panel starts a shell, and
//! in it a person may start `sysdeck` again, whose Terminal panel starts another, and so on:
//! each level has its own tabs and panes (8 and 16) and its own shell, so nothing bounds what
//! they use, and the screen is the same menus drawn inside themselves. The shell that the panel
//! starts says at which level it is (`SYSDECK_DEPTH`), and a sysdeck that finds itself in one
//! has no Terminal panel.

use std::env;

/// The variable the shell of the Terminal panel is started with: how many sysdeck are around it.
pub const VARIABLE: &str = "SYSDECK_DEPTH";

/// The deepest level counted. What is in the environment is not trusted, and nobody makes a number
/// of this size by hand.
const MOST: u32 = 8;

/// The level that a value of the variable says; none or what is not a number is the first.
pub fn depth_of(value: Option<&str>) -> u32 {
    value
        .and_then(|value| value.trim().parse::<u32>().ok())
        .map_or(0, |depth| depth.min(MOST))
}

/// The level of the shell that a panel starts when its own level is `value`.
pub fn shell_depth(value: Option<&str>) -> u32 {
    depth_of(value).saturating_add(1).min(MOST)
}

/// The level of this program, from its environment.
pub fn current_depth() -> u32 {
    depth_of(env::var(VARIABLE).ok().as_deref())
}

/// Whether this program was started inside the shell of a Terminal panel.
pub fn is_nested() -> bool {
    current_depth() >= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_is_not_inside_any_is_at_the_first_level() {
        assert_eq!(depth_of(None), 0);
        assert_eq!(depth_of(Some("")), 0);
        assert_eq!(depth_of(Some("0")), 0);
    }

    #[test]
    fn what_is_not_a_number_is_the_first_level_and_never_an_error() {
        for odd in ["deep", "-1", "1.5", "1 2", "0x2", "١"] {
            assert_eq!(depth_of(Some(odd)), 0, "{odd:?}");
        }
    }

    #[test]
    fn the_level_is_what_the_variable_says_with_spaces_allowed() {
        assert_eq!(depth_of(Some("1")), 1);
        assert_eq!(depth_of(Some(" 3\n")), 3);
    }

    #[test]
    fn a_huge_number_is_held_to_the_most() {
        assert_eq!(depth_of(Some("4000000000")), MOST);
        assert_eq!(depth_of(Some("99999999999999999999")), 0);
        assert_eq!(shell_depth(Some("4000000000")), MOST);
    }

    #[test]
    fn the_shell_of_a_panel_is_one_level_deeper_than_the_panel() {
        assert_eq!(shell_depth(None), 1);
        assert_eq!(shell_depth(Some("1")), 2);
        assert_eq!(shell_depth(Some("garbage")), 1);
    }

    #[test]
    fn it_is_nested_from_the_first_shell_on() {
        assert!(depth_of(Some("1")) >= 1);
        assert!(depth_of(None) < 1);
    }
}
