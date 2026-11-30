use super::*;

fn unit(name: &str, cgroup: &str) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cgroup: cgroup.into(),
        ..UnitUsage::default()
    }
}

fn names(units: &[UnitUsage]) -> Vec<&str> {
    units.iter().map(|u| u.name.as_str()).collect()
}

#[test]
fn the_units_of_the_users_systemd_are_marked_and_the_others_are_not() {
    let marked = of_the_user(vec![unit("app.slice", "/a"), unit("b.scope", "/b")]);

    assert!(marked.iter().all(|u| u.user));
    assert!(!unit("a.service", "/a").user);
}

#[test]
fn the_units_of_both_systemds_are_listed_together() {
    let merged = merge(
        vec![unit("user.slice", "/user.slice")],
        vec![unit("app.slice", "/user.slice/app.slice")],
    );
    assert_eq!(names(&merged), ["user.slice", "app.slice"]);
}

#[test]
fn a_cgroup_that_both_systemds_know_is_listed_once_with_the_system_unit() {
    let manager = "/user.slice/user-1000.slice/user@1000.service";
    let merged = merge(
        vec![unit("user@1000.service", manager)],
        vec![unit("-.slice", manager), unit("app.slice", "/x/app.slice")],
    );
    assert_eq!(names(&merged), ["user@1000.service", "app.slice"]);
}

#[test]
fn units_with_the_same_name_in_different_cgroups_are_both_kept() {
    let merged = merge(
        vec![unit("dbus.service", "/system.slice/dbus.service")],
        vec![unit("dbus.service", "/user.slice/dbus.service")],
    );
    assert_eq!(merged.len(), 2);
}

#[test]
fn without_a_user_systemd_the_tree_is_the_systems_alone() {
    let merged = merge(vec![unit("a.service", "/a")], vec![]);
    assert_eq!(names(&merged), ["a.service"]);
}
