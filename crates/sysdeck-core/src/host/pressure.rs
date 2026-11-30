//! Pressure stall information (PSI): how much of the time work is stuck waiting for the
//! CPU, for memory or for the disk.
//!
//! Use says how busy a resource is; pressure says whether anyone is *suffering* for it,
//! which is what "why is it slow" asks. The kernel keeps it in `/proc/pressure/{cpu,
//! memory,io}`: `some` is the share of the time at least one task was stalled, `full`
//! the share in which every task was, each averaged over 10 seconds, a minute and five
//! minutes. Pure parsing, no I/O.

/// The three averages of one line, in percent of the time.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Averages {
    pub ten_seconds: f64,
    pub minute: f64,
    pub five_minutes: f64,
}

/// The pressure on one resource.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stall {
    /// At least one task was stalled.
    pub some: Averages,
    /// Every task was stalled. Older kernels do not say it for the CPU.
    pub full: Option<Averages>,
}

/// The pressure on each resource; `None` where the kernel does not keep it (it is built
/// without PSI, or switched off with `psi=0`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pressure {
    pub cpu: Option<Stall>,
    pub memory: Option<Stall>,
    pub io: Option<Stall>,
}

/// Reads the text of one of the files: `some avg10=0.00 avg60=0.00 avg300=0.00 total=0`,
/// then the same for `full`.
pub fn parse(text: &str) -> Result<Stall, String> {
    let (mut some, mut full) = (None, None);
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("some") => some = Some(averages(words)?),
            Some("full") => full = Some(averages(words)?),
            _ => {}
        }
    }
    Ok(Stall {
        some: some.ok_or("pressure has no `some` line")?,
        full,
    })
}

fn averages<'a>(words: impl Iterator<Item = &'a str>) -> Result<Averages, String> {
    let (mut ten, mut minute, mut five) = (None, None, None);
    for word in words {
        let Some((key, value)) = word.split_once('=') else {
            continue;
        };
        let slot = match key {
            "avg10" => &mut ten,
            "avg60" => &mut minute,
            "avg300" => &mut five,
            _ => continue,
        };
        *slot = Some(
            value
                .parse::<f64>()
                .map_err(|e| format!("pressure {key}: {e}"))?,
        );
    }
    Ok(Averages {
        ten_seconds: ten.ok_or("pressure has no avg10")?,
        minute: minute.ok_or("pressure has no avg60")?,
        five_minutes: five.ok_or("pressure has no avg300")?,
    })
}

#[cfg(test)]
mod tests;
