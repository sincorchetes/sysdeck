//! The only kernel settings sysdeck changes, each with what it may be set to.
//!
//! A closed list: keys such as `kernel.core_pattern` or `kernel.modprobe` name programs the
//! kernel runs as root. Settings that protect the machine are only taken in the direction
//! that does not weaken it.

/// What a key takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// A whole number within these bounds.
    Number(i64, i64),
    /// This many numbers, each within the bounds and none below the one before it.
    Numbers(usize, i64, i64),
    Word(&'static [&'static str]),
}

const GIB: i64 = 1 << 30;
const MILLION: i64 = 1_000_000;

use Rule::{Number, Numbers, Word};

pub const KEYS: &[(&str, Rule)] = &[
    ("fs.file-max", Number(65_536, 100 * MILLION)),
    ("fs.inotify.max_user_instances", Number(128, 65_536)),
    ("fs.inotify.max_user_watches", Number(8_192, 4 * MILLION)),
    ("fs.protected_fifos", Number(1, 2)),
    ("fs.protected_hardlinks", Number(1, 1)),
    ("fs.protected_regular", Number(1, 2)),
    ("fs.protected_symlinks", Number(1, 1)),
    ("kernel.dmesg_restrict", Number(1, 1)),
    ("kernel.keys.maxbytes", Number(20_000, 100 * MILLION)),
    ("kernel.keys.maxkeys", Number(200, MILLION)),
    ("kernel.kptr_restrict", Number(1, 2)),
    ("kernel.nmi_watchdog", Number(0, 1)),
    ("kernel.panic", Number(0, 600)),
    ("kernel.panic_on_oops", Number(0, 1)),
    // 2 is the kernel's own: below it, any user may profile the kernel.
    ("kernel.perf_event_paranoid", Number(2, 3)),
    ("kernel.pid_max", Number(32_768, 4_194_304)),
    // Never -1 nor the whole second: realtime tasks could then take every processor.
    ("kernel.sched_rt_runtime_us", Number(500_000, 990_000)),
    // 0 is taken, for the profile of realtime desktops that the user chose: it trades the
    // slowing of split locks, a way for a local user to slow the others, for games that need it.
    ("kernel.split_lock_mitigate", Number(0, 1)),
    ("kernel.threads-max", Number(1_024, 4_194_304)),
    ("kernel.yama.ptrace_scope", Number(1, 3)),
    // Off, the traffic of the bridges of machines and containers would skip the firewall.
    ("net.bridge.bridge-nf-call-ip6tables", Number(1, 1)),
    ("net.bridge.bridge-nf-call-iptables", Number(1, 1)),
    (
        "net.core.default_qdisc",
        Word(&["fq", "fq_codel", "cake", "pfifo_fast"]),
    ),
    ("net.core.netdev_max_backlog", Number(1_000, MILLION)),
    ("net.core.rmem_max", Number(4_096, GIB)),
    ("net.core.somaxconn", Number(128, 65_535)),
    ("net.core.wmem_max", Number(4_096, GIB)),
    ("net.ipv4.conf.all.accept_redirects", Number(0, 0)),
    ("net.ipv4.conf.all.rp_filter", Number(1, 2)),
    ("net.ipv4.conf.all.send_redirects", Number(0, 0)),
    ("net.ipv4.ip_forward", Number(0, 1)),
    ("net.ipv4.ip_local_port_range", Numbers(2, 1_024, 65_535)),
    ("net.ipv4.neigh.default.gc_thresh1", Number(128, MILLION)),
    ("net.ipv4.neigh.default.gc_thresh2", Number(512, MILLION)),
    ("net.ipv4.neigh.default.gc_thresh3", Number(1_024, MILLION)),
    (
        "net.ipv4.tcp_congestion_control",
        Word(&["bbr", "cubic", "reno"]),
    ),
    ("net.ipv4.tcp_fastopen", Number(0, 3)),
    ("net.ipv4.tcp_fin_timeout", Number(10, 120)),
    ("net.ipv4.tcp_keepalive_time", Number(60, 7_200)),
    ("net.ipv4.tcp_max_syn_backlog", Number(128, MILLION)),
    ("net.ipv4.tcp_mtu_probing", Number(0, 2)),
    ("net.ipv4.tcp_rmem", Numbers(3, 4_096, GIB)),
    ("net.ipv4.tcp_slow_start_after_idle", Number(0, 1)),
    ("net.ipv4.tcp_syncookies", Number(1, 2)),
    ("net.ipv4.tcp_tw_reuse", Number(0, 2)),
    ("net.ipv4.tcp_wmem", Numbers(3, 4_096, GIB)),
    (
        "net.netfilter.nf_conntrack_max",
        Number(16_384, 16 * MILLION),
    ),
    ("vm.compaction_proactiveness", Number(0, 100)),
    ("vm.dirty_background_ratio", Number(1, 50)),
    ("vm.dirty_expire_centisecs", Number(100, 60_000)),
    ("vm.dirty_ratio", Number(5, 90)),
    ("vm.dirty_writeback_centisecs", Number(100, 60_000)),
    ("vm.laptop_mode", Number(0, 60)),
    ("vm.max_map_count", Number(65_530, 2_147_483_642)),
    // At most 256 MiB: more would leave a small machine without memory at every boot.
    ("vm.min_free_kbytes", Number(16_384, 262_144)),
    ("vm.overcommit_memory", Number(0, 2)),
    ("vm.page-cluster", Number(0, 5)),
    // Never on: any user who used up the memory could then stop the kernel.
    ("vm.panic_on_oom", Number(0, 0)),
    ("vm.swappiness", Number(0, 200)),
    ("vm.vfs_cache_pressure", Number(10, 500)),
];

pub fn rule(key: &str) -> Option<Rule> {
    KEYS.iter().find(|(k, _)| *k == key).map(|(_, r)| *r)
}

impl Rule {
    /// The value written the one way, or `None` if the key does not take it.
    pub fn accept(self, value: &str) -> Option<String> {
        let number =
            |text: &str, min, max| text.parse::<i64>().ok().filter(|n| (min..=max).contains(n));
        match self {
            Number(min, max) => number(value.trim(), min, max).map(|n| n.to_string()),
            Numbers(count, min, max) => {
                let found: Vec<i64> = value
                    .split_whitespace()
                    .map(|v| number(v, min, max))
                    .collect::<Option<_>>()?;
                let rising = found.iter().zip(found.iter().skip(1)).all(|(a, b)| a <= b);
                (found.len() == count && rising).then(|| {
                    let words: Vec<_> = found.iter().map(i64::to_string).collect();
                    words.join(" ")
                })
            }
            Word(words) => words
                .iter()
                .find(|w| **w == value.trim())
                .map(|w| (*w).to_owned()),
        }
    }
}
