//! `real_check <btrfs|zfs|luks|raid|lvm|tui-btrfs|tui-zfs> /dev/vdb ...`: the checks of `sysdeck_volumes::real_check`, for
//! the virtual machine of `nix/tests/volumes.nix`. They change the disks they are given.

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(which) = args.next() else {
        eprintln!("usage: real_check <btrfs|zfs|luks|raid|lvm|tui-btrfs|tui-zfs> <device>...");
        return ExitCode::FAILURE;
    };
    let devices: Vec<String> = args.collect();
    if sysdeck_volumes::real_check::run(&which, &devices).await {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
