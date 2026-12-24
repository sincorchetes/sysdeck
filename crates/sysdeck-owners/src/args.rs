//! What the probe is started with: the user that must own an owner's file, then the names of the
//! executables that are owners. The service that starts it gives them; they are bounded all the
//! same, so that the probe never takes an argument as it comes.
//!
//! A probe that a unit of the user manager starts for one service (`--client NAME`) is also told
//! which program may be at the other end of its socket.

const MOST_NAMES: usize = 16;
const MOST_NAME: usize = 64;
const CLIENT: &str = "--client";

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    /// The only program that may use the probe: the service it works for. `None` for a probe that
    /// is the child of its service, whose channel nobody else has.
    pub client: Option<String>,
    pub trusted: u32,
    pub names: Vec<String>,
}

/// The arguments, or nothing if they are not what a service or a unit gives.
pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Option<Args> {
    let mut args = args.into_iter().peekable();
    let client = match args.next_if(|first| first == CLIENT) {
        Some(_) => Some(args.next().filter(|name| is_a_file_name(name))?),
        None => None,
    };
    let trusted = args.next()?.parse().ok()?;
    let names: Vec<String> = args.collect();
    // No names at all is the probe that tells programs apart and has no owner to tell: it refuses
    // every question of the first kind.
    let fine = names.len() <= MOST_NAMES && names.iter().all(|name| is_a_file_name(name));
    fine.then_some(Args {
        client,
        trusted,
        names,
    })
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

    fn parsed(args: &[&str]) -> Option<Args> {
        parse(args.iter().map(|arg| (*arg).to_owned()))
    }

    fn args(client: Option<&str>, trusted: u32, names: &[&str]) -> Option<Args> {
        Some(Args {
            client: client.map(str::to_owned),
            trusted,
            names: names.iter().map(|name| (*name).to_owned()).collect(),
        })
    }

    #[test]
    fn the_user_and_the_names_are_taken() {
        assert_eq!(
            parsed(&["0", "sysdeck", "sysdeck-window"]),
            args(None, 0, &["sysdeck", "sysdeck-window"])
        );
    }

    #[test]
    fn no_names_is_the_probe_of_programs() {
        assert_eq!(parsed(&["0"]), args(None, 0, &[]));
    }

    #[test]
    fn a_client_comes_first_and_is_kept_apart_from_the_names() {
        assert_eq!(
            parsed(&["--client", "sysdeck-clipboardd", "0", "sysdeck"]),
            args(Some("sysdeck-clipboardd"), 0, &["sysdeck"])
        );
    }

    #[test]
    fn a_client_that_is_missing_or_is_not_a_file_name_is_refused() {
        assert_eq!(parsed(&["--client"]), None);
        assert_eq!(parsed(&["--client", "0"]), None);
        assert_eq!(parsed(&["--client", "", "0"]), None);
        assert_eq!(parsed(&["--client", "a/b", "0"]), None);
        assert_eq!(parsed(&["--client", "a\nb", "0"]), None);
        assert_eq!(parsed(&["--client", &"a".repeat(MOST_NAME + 1), "0"]), None);
    }

    #[test]
    fn the_word_of_the_client_is_only_one_where_it_comes_first() {
        // After the user it is one more name, and no client is set: nobody is let in by it.
        assert_eq!(
            parsed(&["0", "--client", "x"]),
            args(None, 0, &["--client", "x"])
        );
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
