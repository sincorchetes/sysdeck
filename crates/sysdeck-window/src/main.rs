//! `sysdeck-window`: sysdeck in a window of its own, drawn with the GPU, so no other terminal
//! is needed. The terminals that already show sysdeck keep working.

use std::process::ExitCode;

use sysdeck_window::{mode::Mode, window::App};
use winit::event_loop::{ControlFlow, EventLoop};

fn run(mode: Mode) -> Result<(), String> {
    let event_loop = EventLoop::<()>::with_user_event()
        .build()
        .map_err(|e| format!("there is no display to open a window on: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::new(event_loop.create_proxy(), mode);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.failure.map_or(Ok(()), Err)
}

fn main() -> ExitCode {
    // What the program inside shows and what is typed into it pass through here: a crash leaves
    // no core file (L12 of the security audit).
    sysdeck_core::hardening::leave_no_core_file("sysdeck-window");
    let mode = match sysdeck_window::mode::from_env() {
        Ok(mode) => mode,
        Err(code) => return ExitCode::from(code),
    };
    match run(mode) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("sysdeck-window: {reason}");
            ExitCode::FAILURE
        }
    }
}
