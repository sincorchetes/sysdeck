//! Integration test: the netlink reader against the real kernel.
//!
//! The kernel only serves nftables dumps to processes with `CAP_NET_ADMIN`, so
//! the expected outcome depends on who runs the test. Both branches are strict:
//! a reader that returns the wrong thing in either case fails.

use sysdeck_testutil::has_cap_net_admin;
use sysdeckd::{
    netlink::NftablesNetlink,
    source::{RuleError, RuleSource},
};
use tokio::runtime::Handle;

#[tokio::test]
async fn the_kernel_decides_whether_the_ruleset_can_be_read() {
    let result = NftablesNetlink::new(Handle::current()).rules().await;
    if has_cap_net_admin() {
        let rules = result.expect("a process with CAP_NET_ADMIN must be able to read the rules");
        eprintln!("netlink: read {} rules", rules.len());
    } else {
        assert_eq!(result, Err(RuleError::PermissionDenied));
    }
}
