//! The profiles that come with sysdeck: generic starting points, not measured tunings.

pub const BUILTIN: &[(&str, &[(&str, &str)])] = &[
    ("laptop", LAPTOP),
    ("desktop-realtime", DESKTOP_REALTIME),
    ("desktop-balanced", DESKTOP_BALANCED),
    ("server", SERVER),
    ("server-containers", CONTAINERS),
    ("server-kubernetes", KUBERNETES),
];

/// Fewer writes and wake-ups, to stretch the battery.
const LAPTOP: &[(&str, &str)] = &[
    ("kernel.nmi_watchdog", "0"),
    ("vm.dirty_expire_centisecs", "3000"),
    ("vm.dirty_writeback_centisecs", "1500"),
    ("vm.laptop_mode", "5"),
    ("vm.swappiness", "30"),
    ("vm.vfs_cache_pressure", "50"),
];

/// Latency first: games and multimedia. Realtime priorities themselves are not a sysctl.
const DESKTOP_REALTIME: &[(&str, &str)] = &[
    ("fs.inotify.max_user_watches", "524288"),
    ("kernel.nmi_watchdog", "0"),
    ("kernel.split_lock_mitigate", "0"),
    ("net.ipv4.tcp_fastopen", "3"),
    ("net.ipv4.tcp_slow_start_after_idle", "0"),
    ("vm.compaction_proactiveness", "0"),
    ("vm.dirty_background_ratio", "5"),
    ("vm.dirty_ratio", "10"),
    ("vm.max_map_count", "2147483642"),
    ("vm.page-cluster", "0"),
    ("vm.swappiness", "10"),
];

const DESKTOP_BALANCED: &[(&str, &str)] = &[
    ("fs.inotify.max_user_instances", "1024"),
    ("fs.inotify.max_user_watches", "524288"),
    ("net.core.default_qdisc", "fq"),
    ("net.ipv4.tcp_congestion_control", "bbr"),
    ("net.ipv4.tcp_mtu_probing", "1"),
    ("vm.max_map_count", "1048576"),
    ("vm.swappiness", "30"),
    ("vm.vfs_cache_pressure", "50"),
];

/// Services installed on the machine: many connections, and hardening.
const SERVER: &[(&str, &str)] = &[
    ("fs.file-max", "2097152"),
    ("fs.protected_hardlinks", "1"),
    ("fs.protected_symlinks", "1"),
    ("kernel.dmesg_restrict", "1"),
    ("kernel.kptr_restrict", "2"),
    ("kernel.panic", "10"),
    ("net.core.netdev_max_backlog", "5000"),
    ("net.core.somaxconn", "4096"),
    ("net.ipv4.conf.all.accept_redirects", "0"),
    ("net.ipv4.conf.all.rp_filter", "1"),
    ("net.ipv4.conf.all.send_redirects", "0"),
    ("net.ipv4.ip_local_port_range", "1024 65535"),
    ("net.ipv4.tcp_fin_timeout", "30"),
    ("net.ipv4.tcp_max_syn_backlog", "8192"),
    ("net.ipv4.tcp_syncookies", "1"),
    ("net.ipv4.tcp_tw_reuse", "1"),
    ("vm.swappiness", "10"),
];

/// Forwarding for container networks. The bridge keys need the `br_netfilter` module.
const CONTAINERS: &[(&str, &str)] = &[
    ("fs.file-max", "2097152"),
    ("fs.inotify.max_user_instances", "8192"),
    ("fs.inotify.max_user_watches", "1048576"),
    ("kernel.keys.maxkeys", "2000"),
    ("kernel.pid_max", "4194304"),
    ("net.bridge.bridge-nf-call-ip6tables", "1"),
    ("net.bridge.bridge-nf-call-iptables", "1"),
    ("net.core.somaxconn", "4096"),
    ("net.ipv4.ip_forward", "1"),
    ("net.netfilter.nf_conntrack_max", "262144"),
    ("vm.max_map_count", "262144"),
];

/// What the kubelet expects, plus room for many pods.
const KUBERNETES: &[(&str, &str)] = &[
    ("fs.file-max", "2097152"),
    ("fs.inotify.max_user_instances", "8192"),
    ("fs.inotify.max_user_watches", "1048576"),
    ("kernel.keys.maxbytes", "25000000"),
    ("kernel.keys.maxkeys", "1000000"),
    ("kernel.panic", "10"),
    ("kernel.panic_on_oops", "1"),
    ("kernel.pid_max", "4194304"),
    ("net.bridge.bridge-nf-call-ip6tables", "1"),
    ("net.bridge.bridge-nf-call-iptables", "1"),
    ("net.core.somaxconn", "32768"),
    ("net.ipv4.ip_forward", "1"),
    ("net.ipv4.neigh.default.gc_thresh1", "80000"),
    ("net.ipv4.neigh.default.gc_thresh2", "90000"),
    ("net.ipv4.neigh.default.gc_thresh3", "100000"),
    ("net.netfilter.nf_conntrack_max", "1000000"),
    ("vm.max_map_count", "262144"),
    ("vm.overcommit_memory", "1"),
    ("vm.panic_on_oom", "0"),
    ("vm.swappiness", "0"),
];
