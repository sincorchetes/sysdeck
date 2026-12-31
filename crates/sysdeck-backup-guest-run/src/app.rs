//! Where the real things are put in: the libvirt of the machine, the paths of the system, the
//! connection on the standard input.

use std::ffi::OsString;
use std::process::ExitCode;

use sysdeck_libvirt_rpc::RpcHypervisor;

use crate::{
    args::{Action, parse},
    cmd::{FAILED, REFUSED, check_libvirt, pin_of, serve_one, sweep_now},
    files::Paths,
    real::RealHost,
    stdin::connection_on_stdin,
};

/// The binary, from the arguments after its name.
pub fn run(args: &[OsString]) -> ExitCode {
    ExitCode::from(match parse(args) {
        Err(usage) => {
            eprintln!("{usage}");
            REFUSED
        }
        Ok(Action::Serve) => serve_with(Paths::system()),
        Ok(Action::ServeVouched) => serve_with(Paths {
            libvirt: None,
            ..Paths::system()
        }),
        Ok(Action::Check) => check_libvirt(Paths::system().libvirt.as_deref()),
        Ok(Action::CheckVouched) => check_libvirt(None),
        // Not held back by what libvirt asks polkit (`cmd::serve_one`): it only thaws.
        Ok(Action::Sweep) => sweep_now(&Paths::system(), &RpcHypervisor::system()),
        Ok(Action::Pin(uuid)) => pin_of(
            &RpcHypervisor::system_read_only(),
            uuid,
            &mut std::io::stdout(),
        ),
    })
}

/// The connection that systemd accepted, served with the paths of the system.
fn serve_with(paths: Paths) -> u8 {
    match connection_on_stdin() {
        Ok(stream) => serve_one(stream, &paths, &RpcHypervisor::system(), &RealHost),
        Err(_) => {
            eprintln!("sysdeck-backup-guest-run: the standard input is not a connection");
            FAILED
        }
    }
}
