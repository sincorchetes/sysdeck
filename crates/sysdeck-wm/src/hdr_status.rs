//! `sysdeck-wm --hdr-status`: whether each monitor of the session that is on is driven in HDR, read from
//! the file that the compositor writes (`sysdeck_monitors::hdr`), so that it needs no log and no tool of
//! the card. It starts nothing: it only reads, and it can be run inside the session.
//!
//! The exit code says which of the answers it is: 0 for the monitors, 1 if HDR was not asked for (there
//! is no file), 2 if there is no session to ask, 3 if the file is not what the compositor writes.

use std::process::ExitCode;

use sysdeck_monitors::Folders;
use sysdeck_monitors::hdr::{Monitor, Reason, Report, Status, read};

pub fn run() -> ExitCode {
    let report = Folders::of_session().map(|folders| read(&folders));
    let (text, code) = describe(report);
    if code == 0 {
        print!("{text}");
    } else {
        eprint!("{text}");
    }
    ExitCode::from(code)
}

/// What is said, and the exit code. `None` is no session to ask.
pub fn describe(report: Option<Report>) -> (String, u8) {
    match report {
        None => (
            "sysdeck-wm: there is no session to ask: WAYLAND_DISPLAY and XDG_RUNTIME_DIR say which compositor.\n"
                .to_owned(),
            2,
        ),
        Some(Report::NotAsked) => (
            "HDR is not asked for in this session (or sysdeck-wm is not running): start it with SYSDECK_WM_HDR=1, or set programs.sysdeck.wm.hdr.enable on NixOS.\n"
                .to_owned(),
            1,
        ),
        Some(Report::Unreadable) => (
            "sysdeck-wm: the file of the HDR state is not what the compositor writes.\n".to_owned(),
            3,
        ),
        Some(Report::Monitors(monitors)) if monitors.is_empty() => {
            ("No monitor is lit.\n".to_owned(), 0)
        }
        Some(Report::Monitors(monitors)) => (lines(&monitors), 0),
    }
}

fn lines(monitors: &[Monitor]) -> String {
    monitors
        .iter()
        .map(|monitor| format!("{}: {}\n", monitor.name, said(monitor.status)))
        .collect()
}

fn said(status: Status) -> &'static str {
    match status {
        Status::Sdr => "SDR",
        Status::Hdr => "HDR10 (PQ, BT.2020, ten bits)",
        Status::Refused(Reason::Test) => {
            "SDR, HDR was refused (the test of the commit failed, or the card gave no framebuffer of ten bits): the log says why"
        }
        Status::Refused(Reason::Modeset) => {
            "SDR, HDR was refused (the modeset failed): the log says why"
        }
    }
}

#[cfg(test)]
mod tests;
