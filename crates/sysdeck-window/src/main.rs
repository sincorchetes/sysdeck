//! `sysdeck-window`: sysdeck in a window of its own, drawn with the GPU, so no other terminal
//! is needed. The terminals that already show sysdeck keep working.

use std::process::ExitCode;

use sysdeck_window::{mode::Mode, window::App};
use winit::event_loop::{ControlFlow, EventLoop};

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mode = Mode::from_arguments(&arguments)
        .ok_or("usage: sysdeck-window [--terminal | --apps | --greeter]")?;
    let event_loop = EventLoop::<()>::with_user_event()
        .build()
        .map_err(|e| format!("there is no display to open a window on: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App::new(event_loop.create_proxy(), mode);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.failure.map_or(Ok(()), Err)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("sysdeck-window: {reason}");
            ExitCode::FAILURE
        }
    }
}
