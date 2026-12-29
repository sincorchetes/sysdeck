//! The kiosk compositor of the login screen: so far, the prototype of its scanout.
//!
//! `sysdeck-kiosk [CARD] [blink|cursor|full] [SECONDS]` shows a picture on the first connected
//! output through dumb buffers only and prints what it cost (docs/design/kiosk.md). It needs the
//! card to itself: run it from a console, with no other program holding the display.

mod bench;
mod card;
mod cpu;
mod damage;
mod frame;
mod output;
mod scanout;

use std::path::PathBuf;
use std::process::ExitCode;

use bench::{Report, Scenario};

const DEFAULT_CARD: &str = "/dev/dri/card0";
const DEFAULT_SECONDS: u64 = 10;
/// More than this is a typing mistake, not a measurement.
const MAX_SECONDS: u64 = 600;

fn main() -> ExitCode {
    match run() {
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

fn run() -> Result<Report, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args
        .first()
        .map_or_else(|| PathBuf::from(DEFAULT_CARD), PathBuf::from);
    let scenario = match args.get(1) {
        Some(name) => Scenario::parse(name).ok_or("the scenario is blink, cursor or full")?,
        None => Scenario::Cursor,
    };
    let seconds = match args.get(2) {
        Some(text) => text
            .parse::<u64>()
            .map_err(|_| "the seconds are a number")?,
        None => DEFAULT_SECONDS,
    };
    if seconds == 0 || seconds > MAX_SECONDS {
        return Err(format!("the seconds are 1 to {MAX_SECONDS}"));
    }
    let card = card::Card::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let output = output::find(&card).map_err(|e| e.to_string())?;
    let mut scanout = scanout::DumbScanout::new(card, output).map_err(|e| e.to_string())?;
    let limit = std::time::Duration::from_secs(seconds);
    bench::run(&mut scanout, scenario, limit, bench::BLINK_PERIOD).map_err(|e| e.to_string())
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
    match report.cpu_percent {
        Some(cpu) => println!("cpu          {cpu:.2} % of one core"),
        None => println!("cpu          unknown"),
    }
}
