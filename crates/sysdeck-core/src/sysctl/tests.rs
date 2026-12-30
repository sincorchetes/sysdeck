use super::{keys::KEYS, profiles::BUILTIN, *};

#[test]
fn every_setting_of_every_profile_is_allowed_as_written() {
    for (name, entries) in BUILTIN {
        assert!(is_name(name));
        let settings = builtin(name).unwrap();
        assert_eq!(settings.len(), entries.len(), "{name}");
        for (key, value) in *entries {
            assert_eq!(
                settings.get(*key).map(String::as_str),
                Some(*value),
                "{key}"
            );
        }
    }
    assert_eq!(builtin("none"), None);
}

#[test]
fn no_key_that_runs_a_program_is_on_the_list() {
    for key in [
        "kernel.core_pattern",
        "kernel.modprobe",
        "kernel.poweroff_cmd",
        "kernel.hotplug",
        "fs.binfmt_misc.register",
        "kernel.sysrq",
        "kernel.modules_disabled",
    ] {
        assert!(keys::rule(key).is_none(), "{key}");
    }
    assert!(
        KEYS.windows(2).all(|w| w[0].0 < w[1].0),
        "sorted and unique"
    );
}

#[test]
fn values_out_of_range_or_that_weaken_the_machine_are_refused() {
    let mut settings = Settings::new();
    for (key, value) in [
        ("vm.swappiness", "201"),
        ("vm.swappiness", "ten"),
        ("kernel.kptr_restrict", "0"),
        ("fs.protected_symlinks", "0"),
        ("kernel.sched_rt_runtime_us", "-1"),
        ("net.ipv4.tcp_congestion_control", "evil"),
        ("net.ipv4.tcp_rmem", "9000 5000 9000"),
        ("net.ipv4.ip_local_port_range", "1024"),
        ("vm.swappiness", "10\nkernel.core_pattern = |/x"),
        // Finding A-65 of the audit of 2026-12-29.
        ("kernel.perf_event_paranoid", "1"),
        ("net.bridge.bridge-nf-call-iptables", "0"),
        ("net.bridge.bridge-nf-call-ip6tables", "0"),
        ("vm.panic_on_oom", "1"),
        ("vm.panic_on_oom", "2"),
        ("vm.min_free_kbytes", "262145"),
    ] {
        assert!(!insert(&mut settings, key, value), "{key}={value}");
    }
    assert!(settings.is_empty());
}

#[test]
fn a_file_is_read_and_what_is_not_allowed_is_named() {
    let text = "# c\n; c\n\n-vm/swappiness=  5\nkernel.core_pattern = |/tmp/x\nnonsense\n\
                net.ipv4.tcp_rmem = 4096   131072 6291456\n";
    let parsed = parse(text);
    assert_eq!(parsed.settings["vm.swappiness"], "5");
    assert_eq!(parsed.settings["net.ipv4.tcp_rmem"], "4096 131072 6291456");
    assert_eq!(parsed.left_out, ["kernel.core_pattern"]);
}

#[test]
fn what_is_written_is_read_back_and_says_its_profile() {
    let settings = builtin("laptop").unwrap();
    let text = render("laptop", &settings);
    assert_eq!(parse(&text).settings, settings);
    assert_eq!(profile_of(&text), Some("laptop"));
    assert_eq!(profile_of("# profile: ../x"), None);
}

#[test]
fn a_name_is_also_a_safe_file_name() {
    assert!(is_name("db-server_2.0"));
    for name in ["", ".x", "-x", "a/b", "a b", &"x".repeat(33)] {
        assert!(!is_name(name), "{name:?}");
    }
}
