//! The kiosk compositor of the login screen: so far, the prototype of its scanout.
//!
//! `sysdeck-kiosk [--card PATH] [--scenario blink|cursor|full] [--seconds N]` shows a picture on
//! the first connected output through dumb buffers only and prints what it cost
//! (docs/design/kiosk.md). It needs the card to itself: run it from a console, with no other
//! program holding the display.

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

mod bench;
mod card;
mod child;
mod cli;
mod comeback;
mod cpu;
mod describe;
mod fds;
mod flips;
mod frame;
mod hotplug;
mod keys;
mod libinput;
mod listen;
mod output;
mod plug;
mod scale;
mod scanout;
mod screen;
mod serve;
mod session;
mod step;
mod wall;

use std::process::ExitCode;

use bench::Report;
use step::during;

/// How long the seat has to give the console before the run is given up.
const SEAT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

fn main() -> ExitCode {
    // The window and the greeter run as the same user as the kiosk, in the same unit, and where no
    // policy of SELinux or AppArmor holds them apart (NixOS, `install.sh`) nothing else did: as
    // that user, they could trace the kiosk, which holds the card and the keyboards, or read its
    // memory through `/proc` (finding A-39 of the audit of 2026-12-29). A process that is not
    // dumpable can be traced only by root.
    if let Err(error) = rustix::process::set_dumpable_behavior(
        rustix::process::DumpableBehavior::NotDumpable,
    ) {
        eprintln!("sysdeck-kiosk: the kiosk could not keep its memory to itself: {error}");
    }
    let request = match cli::from_env() {
        Ok(request) => request,
        Err(code) => return ExitCode::from(code),
    };
    if request.keys {
        return finish(listen::run(request.limit));
    }
    if request.serve {
        return finish(serve::run(&request));
    }
    match run(&request) {
        Ok(report) => {
            print_report(&report);
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("sysdeck-kiosk: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(request: &cli::Bench) -> Result<Report, String> {
    let path = &request.card;
    // Declared before the scanout, so that it is let go after it: the devices are the seat's.
    let mut session = None;
    let card = if request.through_seat {
        let mut seat = session::Session::open()
            .map_err(during("open the seat"))
            .map_err(|e| e.to_string())?;
        seat.wait_enabled(SEAT_WAIT)
            .map_err(during("wait for the console"))
            .map_err(|e| e.to_string())?;
        let device = seat
            .open_device(path)
            .map_err(during("open the card through the seat"))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        session = Some(seat);
        card::Card::Seat(device)
    } else {
        card::Card::open(path)
            .map_err(during("open the card"))
            .map_err(|e| format!("{}: {e}", path.display()))?
    };
    // Kept until the end of the run, and let go after the scanout, which is declared below.
    let _seat = session;
    print_card(&card, path);
    let found = output::find(&card);
    let used = found.as_ref().ok().map(|output| output.connector);
    for line in output::list(&card, used).map_err(|e| e.to_string())? {
        println!("{line}");
    }
    let output = found.map_err(|e| e.to_string())?;
    let mut scanout =
        scanout::DumbScanout::new(card, output, request.keep_mapping).map_err(|e| e.to_string())?;
    bench::run(
        &mut scanout,
        request.scenario,
        request.limit,
        bench::BLINK_PERIOD,
    )
    .map_err(|e| e.to_string())
}

/// The card and the driver behind it, so a measurement says which hardware it was made on.
fn print_card(card: &card::Card, path: &std::path::Path) {
    use drm::Device as _;
    match card.get_driver() {
        Ok(driver) => println!(
            "card         {} ({})",
            path.display(),
            driver.name.to_string_lossy()
        ),
        Err(error) => println!("card         {} (driver unknown: {error})", path.display()),
    }
}

fn print_report(report: &Report) {
    let micros = |d: std::time::Duration| d.as_secs_f64() * 1e6;
    let budget = 1e6 / f64::from(report.refresh_hz.max(1));
    println!("scenario     {:?}", report.scenario);
    println!(
        "screen       {}x{} at {} Hz",
        report.size.0, report.size.1, report.refresh_hz
    );
    println!(
        "frames       {} in {:.1} s",
        report.frames,
        report.wall.as_secs_f64()
    );
    println!("copy mean    {:.0} us", micros(report.copy_mean));
    println!("copy p99     {:.0} us", micros(report.copy_p99));
    println!(
        "copy max     {:.0} us   (a frame is {budget:.0} us)",
        micros(report.copy_max)
    );
    println!("{}", describe::cpu_line(report.cpu));
}

/// The code to end with for a run that has nothing to report but whether it worked.
fn finish(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("sysdeck-kiosk: {message}");
            ExitCode::FAILURE
        }
    }
}
