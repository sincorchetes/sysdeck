use super::*;

const FLAGS: [&str; 15] = [
    "NoNewPrivileges",
    "PrivateDevices",
    "PrivateTmp",
    "ProtectKernelTunables",
    "ProtectKernelModules",
    "ProtectControlGroups",
    "PrivateNetwork",
    "ProtectKernelLogs",
    "ProtectClock",
    "ProtectHostname",
    "RestrictSUIDSGID",
    "RestrictRealtime",
    "LockPersonality",
    "MemoryDenyWriteExecute",
    "RemoveIPC",
];

fn settings(closed: bool) -> Settings {
    let mut s = Settings::default();
    for name in FLAGS {
        s.flags.insert(name.into(), closed);
    }
    let text = |s: &mut Settings, k: &str, v: &str| {
        s.texts.insert(k.into(), v.into());
    };
    if closed {
        text(&mut s, "User", "daemon");
        text(&mut s, "ProtectSystem", "strict");
        text(&mut s, "ProtectHome", "yes");
        text(&mut s, "ProtectProc", "invisible");
        text(&mut s, "ProcSubset", "pid");
        s.capabilities = Some(0);
        s.syscalls = Some((true, vec!["@system-service".into()]));
        s.families = Some((true, vec!["AF_UNIX".into()]));
        s.umask = Some(0o077);
        s.read_write = Some(vec!["/var/lib/x".into()]);
        s.confined = Some(true);
        s.read_only = Some(vec![]);
        s.inaccessible = Some(vec![]);
        s.tmpfs = Some(vec![]);
        s.namespaces = Some(0);
    } else {
        text(&mut s, "User", "");
        text(&mut s, "ProtectSystem", "no");
        text(&mut s, "ProtectHome", "no");
        text(&mut s, "ProtectProc", "default");
        text(&mut s, "ProcSubset", "all");
        s.capabilities = Some(u64::MAX);
        s.syscalls = Some((false, vec![]));
        s.families = Some((false, vec![]));
        s.umask = Some(0o000);
        s.read_write = Some(vec!["/".into()]);
        s.confined = Some(false);
        s.read_only = Some(vec![]);
        s.inaccessible = Some(vec![]);
        s.tmpfs = Some(vec![]);
        s.namespaces = Some(u64::MAX);
    }
    s
}

#[test]
fn a_service_with_everything_closed_is_safe() {
    let report = audit("a.service", &settings(true));
    assert_eq!((report.exposure, report.verdict()), (0, Verdict::Safe));
    assert!(report.open.is_empty());
    assert_eq!(report.known, CHECKS.len());
}

#[test]
fn a_service_with_everything_open_is_unsafe() {
    let report = audit("a.service", &settings(false));
    assert_eq!((report.exposure, report.verdict()), (100, Verdict::Unsafe));
    assert_eq!(report.score(), "10.0");
    assert_eq!(report.open.len(), CHECKS.len());
}

#[test]
fn what_the_manager_did_not_say_is_left_out() {
    let report = audit("a.service", &Settings::default());
    assert_eq!((report.exposure, report.known), (0, 0));
}

#[test]
fn a_dynamic_user_is_not_root() {
    let mut s = Settings::default();
    s.texts.insert("User".into(), String::new());
    assert_eq!(audit("a", &s).exposure, 100);
    s.flags.insert("DynamicUser".into(), true);
    assert_eq!(audit("a", &s).exposure, 0);
}

#[test]
fn one_dangerous_capability_leaves_the_set_open() {
    let mut s = Settings {
        capabilities: Some(1 << 21),
        ..Settings::default()
    };
    assert_eq!(audit("a", &s).exposure, 100);
    s.capabilities = Some(1 << 10);
    assert_eq!(audit("a", &s).exposure, 0);
}

#[test]
fn packet_sockets_leave_the_families_open() {
    let mut s = Settings {
        families: Some((true, vec!["AF_UNIX".into(), "AF_PACKET".into()])),
        ..Settings::default()
    };
    assert_eq!(audit("a", &s).exposure, 100);
    s.families = Some((false, vec!["~AF_PACKET".into()]));
    assert_eq!(audit("a", &s).exposure, 0);
}

#[test]
fn the_verdicts_cut_where_systemd_analyze_does() {
    let at = |exposure| {
        Report {
            unit: String::new(),
            exposure,
            open: vec![],
            known: 1,
        }
        .verdict()
    };
    assert_eq!(at(0), Verdict::Safe);
    assert_eq!(at(10), Verdict::Ok);
    assert_eq!(at(40), Verdict::Medium);
    assert_eq!(at(70), Verdict::Exposed);
    assert_eq!(at(90), Verdict::Unsafe);
}

#[test]
fn reports_are_sorted_worst_first_then_by_name() {
    let report = |unit: &str, exposure| Report {
        unit: unit.into(),
        exposure,
        open: vec![],
        known: 1,
    };
    let mut all = vec![report("b", 10), report("c", 50), report("a", 10)];
    sort(&mut all);
    let names: Vec<_> = all.iter().map(|r| r.unit.as_str()).collect();
    assert_eq!(names, ["c", "a", "b"]);
}

#[test]
fn open_findings_come_heaviest_first() {
    let mut s = Settings::default();
    s.flags.insert("RemoveIPC".into(), false);
    s.flags.insert("PrivateTmp".into(), false);
    let names: Vec<_> = audit("a", &s).open.iter().map(|f| f.name).collect();
    assert_eq!(names, ["PrivateTmp", "RemoveIPC"]);
}

#[test]
fn an_allow_list_leaves_open_the_groups_it_names() {
    let s = Settings {
        syscalls: Some((true, vec!["@system-service".into(), "@mount".into()])),
        ..Settings::default()
    };
    let open: Vec<_> = audit("a", &s).open.iter().map(|f| f.name).collect();
    assert_eq!(open, ["SystemCallFilter @mount"]);
}

#[test]
fn a_deny_list_leaves_open_the_groups_it_does_not_name() {
    let s = Settings {
        syscalls: Some((false, vec!["@mount".into()])),
        ..Settings::default()
    };
    let report = audit("a", &s);
    assert!(
        report
            .open
            .iter()
            .all(|f| f.name != "SystemCallFilter @mount")
    );
    assert!(
        report
            .open
            .iter()
            .any(|f| f.name == "SystemCallFilter @swap")
    );
}

#[test]
fn writing_to_the_system_leaves_the_paths_open_and_a_data_folder_does_not() {
    let paths = |p: &str| Settings {
        read_write: Some(vec![p.into()]),
        ..Settings::default()
    };
    for open in ["/", "/etc", "/usr/", "/boot"] {
        assert_eq!(audit("a", &paths(open)).exposure, 100, "{open}");
    }
    assert_eq!(audit("a", &paths("/var/lib/x")).exposure, 0);
}

fn no_protection() -> Settings {
    let mut s = Settings::default();
    s.texts.insert("ProtectSystem".into(), "no".into());
    s.texts.insert("ProtectHome".into(), "no".into());
    s
}

#[test]
fn paths_that_hide_the_system_make_protect_system_no_less_open() {
    assert_eq!(audit("a", &no_protection()).exposure, 100);
    for read_only in [vec!["/"], vec!["/usr", "/etc"]] {
        let s = Settings {
            read_only: Some(read_only.iter().map(ToString::to_string).collect()),
            ..no_protection()
        };
        let open: Vec<_> = audit("a", &s).open.iter().map(|f| f.name).collect();
        assert_eq!(open, ["ProtectHome"], "{read_only:?}");
    }
    let only_usr = Settings {
        read_only: Some(vec!["/usr".into()]),
        ..no_protection()
    };
    assert_eq!(
        audit("a", &only_usr).open.len(),
        2,
        "/usr alone leaves /etc"
    );
}

#[test]
fn paths_that_hide_the_homes_make_protect_home_no_less_open() {
    for hidden in ["inaccessible", "tmpfs", "read_only"] {
        let list = Some(vec!["/home/".to_string()]);
        let mut s = no_protection();
        match hidden {
            "inaccessible" => s.inaccessible = list,
            "tmpfs" => s.tmpfs = list,
            _ => s.read_only = list,
        }
        let open: Vec<_> = audit("a", &s).open.iter().map(|f| f.name).collect();
        assert_eq!(open, ["ProtectSystem"], "{hidden}");
    }
}

#[test]
fn only_the_namespaces_used_to_climb_out_are_open() {
    let at = |mask| {
        let s = Settings {
            namespaces: Some(mask),
            ..Settings::default()
        };
        audit("a", &s).exposure
    };
    assert_eq!(at(0), 0);
    assert_eq!(at(u64::MAX), 100);
    assert_eq!(at(0x1000_0000), 100, "user");
    assert_eq!(at(0x0002_0000), 100, "mount");
    assert_eq!(at(0x4000_0000), 0, "network alone");
}

#[test]
fn the_umask_is_closed_only_when_group_and_others_get_nothing() {
    let open_with = |mask: u32| {
        let mut s = settings(true);
        s.umask = Some(mask);
        audit("a.service", &s)
            .open
            .iter()
            .any(|finding| finding.name == "UMask")
    };
    assert!(!open_with(0o077));
    assert!(!open_with(0o777));
    for mask in [0o000, 0o002, 0o007, 0o022, 0o027, 0o070, 0o072] {
        assert!(open_with(mask), "{mask:o}");
    }
}

#[test]
fn an_umask_the_manager_did_not_tell_is_left_out() {
    let mut s = settings(true);
    s.umask = None;
    let report = audit("a.service", &s);
    assert_eq!(report.known, CHECKS.len() - 1);
    assert!(report.open.iter().all(|finding| finding.name != "UMask"));
}
