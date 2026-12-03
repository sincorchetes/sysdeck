use super::*;

#[test]
fn a_repository_needs_an_id_that_can_be_sent_back() {
    let repo = Repo::parse("baseos", "Base\u{1b}[2J OS", true).unwrap();
    assert_eq!(repo.id, "baseos");
    assert!(!repo.description.contains('\u{1b}'), "{repo:?}");
    for bad in ["", "a\nb", &"x".repeat(MAX_REPO_ID + 1)] {
        assert_eq!(Repo::parse(bad, "", true), None, "{bad:?}");
    }
}

#[test]
fn what_the_daemon_can_do_with_repositories_is_in_its_roles() {
    let can = |roles| {
        let daemon = Daemon {
            roles,
            ..Daemon::default()
        };
        (
            daemon.lists_repos(),
            daemon.enables_repos(),
            daemon.removes_repos(),
        )
    };
    assert_eq!(can(0), (false, false, false));
    assert_eq!(can(1 << 6), (true, false, false));
    assert_eq!(can(1 << 15), (false, true, false));
    assert_eq!(can(1 << 32), (false, false, true));
}
