//! Integration test: the netlink reader against the real kernel.
//!
//! The kernel only serves nftables dumps to processes with `CAP_NET_ADMIN`, so
//! the expected outcome depends on who runs the test. Both branches are strict:
//! a reader that returns the wrong thing in either case fails.

use sysdeckd::{
    netlink::NftablesNetlink,
    source::{RuleError, RuleSource},
};

const CAP_NET_ADMIN: u32 = 12;

/// Whether this process holds `CAP_NET_ADMIN` (bit 12 of `CapEff` in /proc).
fn has_cap_net_admin() -> bool {
    let status = std::fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
    let cap_eff = status
        .lines()
        .find_map(|l| l.strip_prefix("CapEff:"))
        .expect("CapEff line");
    let mask = u64::from_str_radix(cap_eff.trim(), 16).expect("hex capability mask");
    mask & (1 << CAP_NET_ADMIN) != 0
}

#[tokio::test]
async fn the_kernel_decides_whether_the_ruleset_can_be_read() {
    let result = NftablesNetlink.rules().await;
    if has_cap_net_admin() {
        let rules = result.expect("a process with CAP_NET_ADMIN must be able to read the rules");
        eprintln!("netlink: read {} rules", rules.len());
    } else {
        assert_eq!(result, Err(RuleError::PermissionDenied));
    }
}
