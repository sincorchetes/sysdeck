#![allow(clippy::unwrap_used)]

use super::*;

fn session() -> Environment {
    Environment {
        home: Some("/home/u".into()),
        runtime: Some("/run/user/1000".into()),
        cache_home: None,
        mesa_cache: None,
        wayland_display: Some("wayland-1".into()),
    }
}

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

#[test]
fn the_plan_gives_a_private_folder_the_whole_socket_and_the_caches_of_the_home() {
    let planned = plan(&session()).unwrap();
    assert_eq!(planned.runtime, Path::new("/run/user/1000"));
    assert_eq!(
        planned.private,
        Path::new("/run/user/1000/sysdeck-xwayland")
    );
    assert_eq!(planned.wayland, Path::new("/run/user/1000/wayland-1"));
    assert_eq!(
        planned.caches,
        paths(&[
            "/home/u/.cache/mesa_shader_cache",
            "/home/u/.cache/mesa_shader_cache_db"
        ])
    );
}

#[test]
fn a_whole_path_to_the_socket_stays_as_it_is() {
    let mut environment = session();
    environment.wayland_display = Some("/run/user/1000/other/wayland-9".into());
    let planned = plan(&environment).unwrap();
    assert_eq!(planned.wayland, Path::new("/run/user/1000/other/wayland-9"));
}

#[test]
fn a_runtime_directory_that_is_missing_or_not_whole_is_no_plan() {
    for runtime in [None, Some(OsString::from("run/user")), Some("".into())] {
        let mut environment = session();
        environment.runtime = runtime;
        assert_eq!(plan(&environment), Err(Problem::NoRuntimeDirectory));
    }
}

#[test]
fn a_socket_name_that_walks_out_of_the_runtime_directory_is_no_plan() {
    for name in [
        None,
        Some(""),
        Some(".."),
        Some("../x"),
        Some("a/b"),
        Some("."),
    ] {
        let mut environment = session();
        environment.wayland_display = name.map(OsString::from);
        assert_eq!(
            plan(&environment),
            Err(Problem::NoWaylandDisplay),
            "{name:?}"
        );
    }
}

#[test]
fn mesa_is_looked_for_where_it_looks_for_its_cache() {
    let base = |environment: &Environment| plan(environment).unwrap().caches.first().cloned();
    let mut environment = session();
    environment.cache_home = Some("/cache".into());
    assert_eq!(base(&environment), Some("/cache/mesa_shader_cache".into()));
    environment.mesa_cache = Some("/mesa".into());
    assert_eq!(base(&environment), Some("/mesa/mesa_shader_cache".into()));
    // What is not a whole path is not trusted, and the next one is looked at.
    environment.mesa_cache = Some("mesa".into());
    assert_eq!(base(&environment), Some("/cache/mesa_shader_cache".into()));
    environment.cache_home = Some("cache".into());
    assert_eq!(
        base(&environment),
        Some("/home/u/.cache/mesa_shader_cache".into())
    );
    environment.home = None;
    assert_eq!(base(&environment), None);
    assert!(plan(&environment).unwrap().caches.is_empty());
}

#[test]
fn the_nodes_of_the_proprietary_driver_are_those_that_start_with_its_name() {
    let names = [
        "card0",
        "nvidia0",
        "null",
        "nvidiactl",
        "nvidia-uvm",
        "dri",
        "tty",
    ];
    let found = nvidia_nodes(names.iter().map(OsString::from));
    assert_eq!(
        found,
        paths(&["/dev/nvidia0", "/dev/nvidiactl", "/dev/nvidia-uvm"])
    );
    assert!(nvidia_nodes([]).is_empty());
}

#[test]
fn there_are_never_more_nodes_than_the_most() {
    let names = (0..MOST_NODES + 10).map(|number| OsString::from(format!("nvidia{number}")));
    let found = nvidia_nodes(names);
    assert_eq!(found.len(), MOST_NODES);
    assert_eq!(found.last(), Some(&PathBuf::from("/dev/nvidia63")));
}

#[test]
fn what_is_there_is_left_and_what_the_user_asked_for_is_left_even_if_it_is_not() {
    let planned = plan(&session()).unwrap();
    let there = |path: &Path| {
        [
            "/dev/dri",
            "/dev/null",
            "/dev/nvidia0",
            "/home/u/.cache/mesa_shader_cache",
            "/dev/log",
        ]
        .contains(&path.to_str().unwrap())
    };
    let extra = Wanted {
        folders: paths(&["/more"]),
        devices: paths(&["/dev/missing"]),
        sockets: paths(&["/run/other.sock"]),
    };
    let got = wanted(
        &planned,
        paths(&["/dev/nvidia0", "/dev/nvidiactl"]),
        extra,
        there,
    );
    assert_eq!(
        got.folders,
        paths(&[
            "/run/user/1000/sysdeck-xwayland",
            "/home/u/.cache/mesa_shader_cache",
            "/more"
        ])
    );
    assert_eq!(
        got.devices,
        paths(&["/dev/dri", "/dev/null", "/dev/nvidia0", "/dev/missing"])
    );
    // The compositor and its own folder, the log (the cache of names is not there), what was asked.
    assert_eq!(
        got.sockets,
        [
            planned.wayland.clone(),
            planned.private.clone(),
            PathBuf::from("/dev/log"),
            PathBuf::from("/run/other.sock"),
        ]
    );
}

#[test]
fn the_private_folder_and_the_compositor_are_left_even_when_nothing_else_is_there() {
    let planned = plan(&session()).unwrap();
    let got = wanted(&planned, Vec::new(), Wanted::default(), |_| false);
    assert_eq!(got.folders, paths(&["/run/user/1000/sysdeck-xwayland"]));
    assert!(got.devices.is_empty());
    assert_eq!(got.sockets, [planned.wayland, planned.private]);
}

#[test]
fn the_problems_say_what_is_wrong() {
    assert!(
        Problem::NoRuntimeDirectory
            .to_string()
            .contains("XDG_RUNTIME_DIR")
    );
    assert!(
        Problem::NoWaylandDisplay
            .to_string()
            .contains("WAYLAND_DISPLAY")
    );
}
