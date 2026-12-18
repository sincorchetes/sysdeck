use super::*;

fn path(text: &str) -> HostPath {
    HostPath::new(text).unwrap()
}

fn refusal(result: Result<(), SpecError>) -> PathRefusal {
    match result {
        Err(SpecError::Path(refusal)) => refusal,
        other => panic!("expected a path refusal, got {other:?}"),
    }
}

#[test]
fn good_paths_pass() {
    for good in ["/", "/srv/isos/a.iso", "~/vmshare", "/a/b.c/d-e"] {
        assert_eq!(path(good).as_str(), good);
        assert_eq!(path(good).to_string(), good);
    }
}

#[test]
fn malformed_paths_are_refused() {
    let long = format!("/{}", "a".repeat(MAX_PATH));
    let wide = format!("/{}", "a".repeat(MAX_PATH_COMPONENT + 1));
    for bad in [
        "",
        "relative/path",
        "~",
        "~/",
        "~user/x",
        "/a/../b",
        "/a/./b",
        "/a//b",
        "/a/",
        "/..",
        "/a\0b",
        "/a\nb",
        "/a\u{202E}b",
        "//",
        "./a",
        long.as_str(),
        wide.as_str(),
    ] {
        assert_eq!(
            refusal(HostPath::new(bad).map(drop)),
            PathRefusal::Malformed,
            "{bad:?}"
        );
    }
    assert!(HostPath::new(&format!("/{}", "a".repeat(MAX_PATH_COMPONENT))).is_ok());
}

#[test]
fn the_home_is_expanded_by_whole_components() {
    let home = path("/home/ana");
    assert_eq!(
        path("~/x/y").resolve(&home).unwrap().as_str(),
        "/home/ana/x/y"
    );
    assert_eq!(path("/srv/x").resolve(&home).unwrap().as_str(), "/srv/x");
    assert_eq!(path("~/x").resolve(&path("/")).unwrap().as_str(), "/x");
    assert!(path("~/x").resolve(&path("~/y")).is_err());
}

#[test]
fn below_means_a_proper_child_by_components() {
    let base = path("/a/b");
    assert!(path("/a/b/c").is_below(&base));
    assert!(path("/a/b/c/d").is_below(&base));
    assert!(!path("/a/b").is_below(&base));
    assert!(!path("/a/bc").is_below(&base));
    assert!(!path("/a").is_below(&base));
    assert!(!path("/x/b/c").is_below(&base));
}

#[test]
fn the_allow_list_refuses_unsafe_entries() {
    let home = path("/home/ana");
    for bad in [
        "/",
        "/home",
        "/etc",
        "/var",
        "/root",
        "/home/ana",
        "~/.",
        "/dev/disk",
        "/proc/1",
        "/sys/x",
        "/dev",
    ] {
        let result = HostPath::new(bad).and_then(|entry| AllowList::new(&[entry], &home));
        assert!(result.is_err(), "{bad:?}");
    }
    assert_eq!(
        refusal(AllowList::new(&[path("/dev/x")], &home).map(drop)),
        PathRefusal::DeviceTree
    );
    assert_eq!(
        refusal(AllowList::new(&[path("/etc")], &home).map(drop)),
        PathRefusal::ForbiddenRoot
    );
    assert!(AllowList::new(&[path("/var/lib/libvirt/images"), path("~/images")], &home).is_ok());
}

#[test]
fn a_path_must_be_strictly_inside_an_allowed_folder() {
    let home = path("/home/ana");
    let list = AllowList::new(&[path("/var/lib/libvirt/images"), path("~/isos")], &home).unwrap();
    assert_eq!(list.entries().len(), 2);
    assert_eq!(list.entries()[1].as_str(), "/home/ana/isos");
    for good in [
        "/var/lib/libvirt/images/a.qcow2",
        "~/isos/x.iso",
        "/home/ana/isos/d/x.iso",
    ] {
        assert!(list.permits(&path(good), &home).is_ok(), "{good:?}");
    }
    for bad in [
        "/var/lib/libvirt/images",
        "/var/lib/libvirt/images2/a",
        "/dev/sda",
        "/home/ana/.ssh/id",
        "~/isos",
        "/etc/passwd",
        "~/other/x",
    ] {
        assert_eq!(
            refusal(list.permits(&path(bad), &home)),
            PathRefusal::OutsideAllowList,
            "{bad:?}"
        );
    }
}

#[test]
fn an_empty_allow_list_permits_nothing() {
    let home = path("/home/ana");
    let list = AllowList::new(&[], &home).unwrap();
    assert!(list.permits(&path("/srv/a"), &home).is_err());
}

#[test]
fn only_the_named_single_folders_are_roots() {
    let home = path("/home/ana");
    for fine in ["/srv", "/opt", "/mnt", "/usr"] {
        assert!(check_share_source(&path(fine), &home).is_ok(), "{fine}");
        assert!(AllowList::new(&[path(fine)], &home).is_ok(), "{fine}");
    }
}

#[test]
fn share_sources_must_be_subfolders() {
    let home = path("/home/ana");
    for good in [
        "~/vmshare",
        "/srv/share",
        "/home/ana/a",
        "/home/bob",
        "/var/lib/x",
        "/etc/x",
    ] {
        assert!(check_share_source(&path(good), &home).is_ok(), "{good:?}");
    }
    for (bad, why) in [
        ("/", PathRefusal::ForbiddenRoot),
        ("/home", PathRefusal::ForbiddenRoot),
        ("/etc", PathRefusal::ForbiddenRoot),
        ("/var", PathRefusal::ForbiddenRoot),
        ("/root", PathRefusal::ForbiddenRoot),
        ("/home/ana", PathRefusal::ForbiddenRoot),
        ("/dev/shm", PathRefusal::DeviceTree),
        ("/proc/1", PathRefusal::DeviceTree),
        ("/sys/kernel", PathRefusal::DeviceTree),
    ] {
        assert_eq!(
            refusal(check_share_source(&path(bad), &home)),
            why,
            "{bad:?}"
        );
    }
}
