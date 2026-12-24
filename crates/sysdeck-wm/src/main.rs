//! `sysdeck-wm [PROGRAM [ARG...]]`: the window manager, for now as a window inside another
//! compositor (`docs/design/compositor.md`, step 1). PROGRAM is started inside it.

mod actions;
mod app;
mod bell;
mod budget;
mod buffers;
mod build_info;
mod capture;
mod check;
mod cli;
mod client;
mod clipboard;
mod color_management;
mod color_policy;
mod commit_timing;
mod compat;
mod crash;
mod crossing;
mod fits;
mod fitting;
mod floating;
mod focus_request;
mod framing;
mod gestures;
mod gpu_report;
mod handlers;
mod hdr_status;
mod held;
mod hit;
mod idle;
mod inhibit;
mod input;
mod keys;
mod launcher;
mod layers;
mod lease;
mod limits;
mod lock;
mod logind;
mod marking;
mod monitors;
mod neighbor;
mod pointer;
mod pointers;
mod policy;
mod popups;
mod probe;
mod radios;
mod record;
mod rules;
mod ruling;
mod sandbox;
mod scaled;
mod scaling;
mod screen;
mod shot;
mod spawn;
mod starts;
mod state;
mod swipe;
mod sync;
mod tablet;
mod tearing;
mod tile_edges;
mod tile_resize;
mod tiling;
mod timing;
mod tint;
mod titles;
mod toplevel_drag;
mod toplevels;
mod touch;
mod touchpad;
mod typing;
mod veil;
mod watchdog;
mod wishes;
mod wmconf;
mod workspaces;
mod xsockets;
mod xwayland;

use std::process::ExitCode;

fn main() -> ExitCode {
    crash::install();
    let command = match cli::from_env() {
        Ok(command) => command,
        Err(code) => return ExitCode::from(code),
    };
    match command {
        cli::Command::GpuReport => gpu_report::run(),
        cli::Command::HdrStatus => hdr_status::run(),
        cli::Command::Check(files) => check::run(&files),
        cli::Command::Run(program) => match app::run(&program) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("sysdeck-wm: {error}");
                ExitCode::FAILURE
            }
        },
    }
}
