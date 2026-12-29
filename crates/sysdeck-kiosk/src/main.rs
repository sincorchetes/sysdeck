//! The kiosk compositor of the login screen: so far, the prototype of its scanout.
//!
//! `sysdeck-kiosk [--card PATH] [--scenario blink|cursor|full] [--seconds N]` shows a picture on
//! the first connected output through dumb buffers only and prints what it cost
//! (docs/design/kiosk.md). It needs the card to itself: run it from a console, with no other
//! program holding the display.

mod bench;
mod card;
mod cli;
mod cpu;
mod damage;
mod frame;
mod output;
mod scanout;

use std::process::ExitCode;

use bench::Report;

fn main() -> ExitCode {
    let request = match cli::from_env() {
        Ok(request) => request,
        Err(code) => return ExitCode::from(code),
    };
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
    let card = card::Card::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let output = output::find(&card).map_err(|e| e.to_string())?;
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
