use super::*;

fn os(text: &str) -> Option<OsString> {
    Some(OsString::from(text))
}

#[test]
fn the_state_is_where_xdg_says_and_the_folder_is_under_it() {
    let plan = plan(os("/var/state"), os("/home/u")).unwrap();
    assert_eq!(plan.home, PathBuf::from("/home/u"));
    assert_eq!(plan.folder, PathBuf::from("/var/state/sysdeck/finder"));
}

#[test]
fn without_xdg_the_state_is_the_one_under_the_home() {
    let plan = plan(None, os("/home/u")).unwrap();
    assert_eq!(
        plan.folder,
        PathBuf::from("/home/u/.local/state/sysdeck/finder")
    );
}

#[test]
fn a_state_that_is_not_an_absolute_path_is_not_used() {
    for state in ["", "relative/state", "./state", "~"] {
        let plan = plan(os(state), os("/home/u")).unwrap();
        assert_eq!(
            plan.folder,
            PathBuf::from("/home/u/.local/state/sysdeck/finder"),
            "{state:?}"
        );
    }
}

#[test]
fn no_home_that_is_absolute_is_no_pass_at_all() {
    for home in [None, os(""), os("home/u"), os("."), os("~")] {
        assert_eq!(
            plan(os("/var/state"), home.clone()),
            Err(PlanError::NoHome),
            "{home:?}"
        );
    }
}

#[test]
fn the_home_is_not_changed_and_is_not_the_state() {
    let plan = plan(os("/state"), os("/home/u/")).unwrap();
    assert_eq!(plan.home, PathBuf::from("/home/u/"));
    assert_ne!(plan.folder, plan.home);
}

#[test]
fn the_error_says_what_is_wrong() {
    assert!(PlanError::NoHome.to_string().contains("HOME"));
}
