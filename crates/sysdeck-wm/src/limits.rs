//! Descriptors a compositor holds: each buffer a program shares is a few of them, and a
//! program that resizes asks for new ones all the time. The default soft limit of a service
//! (1024) runs out in a drag of a window, so it is raised at start.

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

/// The most descriptors asked for, however much the hard limit allows: what the compositor
/// runs inherits the limit, and some programs close every descriptor up to it.
const WANTED: u64 = 16_384;

/// The soft limit to set for `current`, or `None` when it already is as high as it can go.
fn raised(current: Rlimit) -> Option<Rlimit> {
    let ceiling = current.maximum.map_or(WANTED, |maximum| maximum.min(WANTED));
    match current.current {
        Some(soft) if soft >= ceiling => None,
        _ => Some(Rlimit {
            current: Some(ceiling),
            maximum: current.maximum,
        }),
    }
}

/// Raises the soft limit of open descriptors. Failing leaves the limit as it was, which
/// only means a drag may run out sooner, so it is reported and not fatal.
pub fn raise_open_files() {
    let Some(limit) = raised(getrlimit(Resource::Nofile)) else {
        return;
    };
    if let Err(error) = setrlimit(Resource::Nofile, limit) {
        eprintln!("sysdeck-wm: could not raise the limit of open files: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(soft: Option<u64>, hard: Option<u64>) -> Rlimit {
        Rlimit {
            current: soft,
            maximum: hard,
        }
    }

    #[test]
    fn a_low_soft_limit_goes_up_to_what_is_wanted() {
        assert_eq!(
            raised(limit(Some(1024), Some(524_288))),
            Some(limit(Some(WANTED), Some(524_288)))
        );
    }

    #[test]
    fn it_never_passes_the_hard_limit() {
        assert_eq!(
            raised(limit(Some(1024), Some(4096))),
            Some(limit(Some(4096), Some(4096)))
        );
    }

    #[test]
    fn a_limit_that_is_already_high_enough_is_left_alone() {
        assert_eq!(raised(limit(Some(WANTED), Some(524_288))), None);
        assert_eq!(raised(limit(Some(4096), Some(4096))), None);
        assert_eq!(raised(limit(Some(100_000), None)), None);
    }

    #[test]
    fn no_limit_at_all_is_set_to_what_is_wanted() {
        assert_eq!(
            raised(limit(None, None)),
            Some(limit(Some(WANTED), None))
        );
    }
}
