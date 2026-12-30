//! `sysdeck-softwindow`: a terminal program in a window drawn with the CPU and `wl_shm`, for the login
//! screen of the kiosk when there is no GPU.

use std::process::ExitCode;

fn main() -> ExitCode {
    // What the program inside shows and what is typed into it pass through here: a crash leaves no
    // core file, as in `sysdeck-window` (L12 of the security audit).
    sysdeck_core::hardening::leave_no_core_file("sysdeck-softwindow");
    // It draws a window: the terminal that the kiosk was started on is not its own.
    sysdeck_core::hardening::leave_the_terminal("sysdeck-softwindow");
    let mode = match sysdeck_softwindow::cli::from_env() {
        Ok(mode) => mode,
        Err(code) => return ExitCode::from(code),
    };
    match sysdeck_softwindow::launch::run(mode) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("sysdeck-softwindow: {reason}");
            ExitCode::FAILURE
        }
    }
}
