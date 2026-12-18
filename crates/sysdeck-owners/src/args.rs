//! What the probe is started with: the user that must own an owner's file, then the names of the
//! executables that are owners. The service that starts it gives them; they are bounded all the
//! same, so that the probe never takes an argument as it comes.

const MOST_NAMES: usize = 16;
const MOST_NAME: usize = 64;

/// The trusted user and the names, or nothing if the arguments are not what a service gives.
pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Option<(u32, Vec<String>)> {
    let mut args = args.into_iter();
    let trusted = args.next()?.parse().ok()?;
    let names: Vec<String> = args.collect();
    // No names at all is the probe that tells programs apart and has no owner to tell: it refuses
    // every question of the first kind.
    let fine = names.len() <= MOST_NAMES && names.iter().all(|name| is_a_file_name(name));
    fine.then_some((trusted, names))
}

fn is_a_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MOST_NAME
        && !name.contains('/')
        && !name.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Option<(u32, Vec<String>)> {
        parse(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn the_user_and_the_names_are_taken() {
        assert_eq!(
            parsed(&["0", "sysdeck", "sysdeck-window"]),
            Some((0, vec!["sysdeck".into(), "sysdeck-window".into()]))
        );
    }

    #[test]
    fn no_names_is_the_probe_of_programs() {
        assert_eq!(parsed(&["0"]), Some((0, vec![])));
    }

    #[test]
    fn what_a_service_would_not_give_is_none() {
        assert_eq!(parsed(&[]), None);
        assert_eq!(parsed(&["root", "sysdeck"]), None);
        assert_eq!(parsed(&["-1", "sysdeck"]), None);
        assert_eq!(parsed(&["0", ""]), None);
        assert_eq!(parsed(&["0", "../sysdeck"]), None);
        assert_eq!(parsed(&["0", "a\nb"]), None);
        assert_eq!(parsed(&["0", &"a".repeat(MOST_NAME + 1)]), None);
    }

    #[test]
    fn the_counts_are_bounded() {
        let many = |count: usize| {
            let mut args = vec!["0".to_owned()];
            args.extend((0..count).map(|n| format!("n{n}")));
            parse(args)
        };
        assert!(many(MOST_NAMES).is_some());
        assert!(many(MOST_NAMES + 1).is_none());
        assert!(parsed(&["0", &"a".repeat(MOST_NAME)]).is_some());
    }
}
