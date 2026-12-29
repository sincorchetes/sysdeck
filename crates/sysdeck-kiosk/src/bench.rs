//! What the scanout costs, for the three things a login screen does.

use std::io;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::cpu;
use crate::damage::{BYTES_PER_PIXEL, Rect};

/// What the benchmark needs of a screen; the real one is `DumbScanout`.
pub trait Screen {
    fn size(&self) -> (u32, u32);
    fn refresh_hz(&self) -> u32;
    /// Shows the picture and says how long the copy took.
    fn present(&mut self, src: &[u8], stride: usize, damage: &[Rect]) -> io::Result<Duration>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    /// The cursor of the text field comes and goes twice a second.
    Blink,
    /// A small rectangle changes at every refresh (typing, a moving cursor).
    Cursor,
    /// Every pixel changes at every refresh: the worst case.
    Full,
}

impl Scenario {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "blink" => Some(Self::Blink),
            "cursor" => Some(Self::Cursor),
            "full" => Some(Self::Full),
            _ => None,
        }
    }
}

/// The cursor of the text field, in pixels.
const CURSOR: (u32, u32) = (12, 24);
/// How long the cursor of the text field stays on, and then off.
pub const BLINK_PERIOD: Duration = Duration::from_millis(500);

pub struct Report {
    pub scenario: Scenario,
    pub size: (u32, u32),
    pub refresh_hz: u32,
    pub frames: usize,
    pub copy_mean: Duration,
    pub copy_p99: Duration,
    pub copy_max: Duration,
    pub wall: Duration,
    pub cpu_percent: Option<f64>,
}

/// Presents frames of `scenario` for `limit`, waiting `pause` after each one that is a blink.
pub fn run<S: Screen>(
    screen: &mut S,
    scenario: Scenario,
    limit: Duration,
    pause: Duration,
) -> io::Result<Report> {
    let size = screen.size();
    let (w, h) = (
        usize::try_from(size.0).unwrap_or(0),
        usize::try_from(size.1).unwrap_or(0),
    );
    let stride = w.saturating_mul(BYTES_PER_PIXEL);
    let mut picture = vec![0u8; stride.saturating_mul(h)];
    screen.present(&picture, stride, &[Rect::full(size)])?;

    let cpu_before = cpu::ticks();
    let started = Instant::now();
    let mut copies = Vec::new();
    let mut frame: u8 = 0;
    while started.elapsed() < limit {
        frame = frame.wrapping_add(1);
        let damage = rect_for(scenario, size, frame);
        paint(&mut picture, stride, size, damage, frame);
        copies.push(screen.present(&picture, stride, &[damage])?);
        if scenario == Scenario::Blink {
            sleep(pause);
        }
    }
    let wall = started.elapsed();
    let cpu_percent = cpu::ticks()
        .zip(cpu_before)
        .map(|(after, before)| cpu_percent(after.saturating_sub(before), wall));
    Ok(summary(scenario, screen, copies, wall, cpu_percent))
}

/// The share of one core that `ticks` of processor time are, in `wall`.
fn cpu_percent(ticks: u64, wall: Duration) -> f64 {
    let used = ticks as f64 / cpu::TICKS_PER_SECOND;
    used / wall.as_secs_f64().max(f64::EPSILON) * 100.0
}

fn rect_for(scenario: Scenario, size: (u32, u32), frame: u8) -> Rect {
    match scenario {
        Scenario::Full => Rect::full(size),
        Scenario::Blink => Rect {
            x: size.0 / 2,
            y: size.1 / 2,
            w: CURSOR.0,
            h: CURSOR.1,
        },
        Scenario::Cursor => Rect {
            x: u32::from(frame)
                .saturating_mul(4)
                .checked_rem(size.0)
                .unwrap_or(0),
            y: size.1 / 2,
            w: CURSOR.0,
            h: CURSOR.1,
        },
    }
}

fn paint(picture: &mut [u8], stride: usize, size: (u32, u32), rect: Rect, frame: u8) {
    let rect = rect.clamped(size);
    let x = usize::try_from(rect.x)
        .unwrap_or(0)
        .saturating_mul(BYTES_PER_PIXEL);
    let len = usize::try_from(rect.w)
        .unwrap_or(0)
        .saturating_mul(BYTES_PER_PIXEL);
    let first = usize::try_from(rect.y).unwrap_or(0);
    for row in first..first.saturating_add(usize::try_from(rect.h).unwrap_or(0)) {
        let start = row.saturating_mul(stride).saturating_add(x);
        if let Some(bytes) = picture.get_mut(start..start.saturating_add(len)) {
            bytes.fill(frame);
        }
    }
}

fn summary<S: Screen>(
    scenario: Scenario,
    screen: &S,
    mut copies: Vec<Duration>,
    wall: Duration,
    cpu_percent: Option<f64>,
) -> Report {
    copies.sort();
    let frames = copies.len();
    let total: Duration = copies
        .iter()
        .fold(Duration::ZERO, |sum, d| sum.saturating_add(*d));
    let last = frames.saturating_sub(1);
    let p99 = frames
        .saturating_mul(99)
        .checked_div(100)
        .unwrap_or(0)
        .min(last);
    Report {
        scenario,
        size: screen.size(),
        refresh_hz: screen.refresh_hz(),
        frames,
        copy_mean: total
            .checked_div(u32::try_from(frames).unwrap_or(u32::MAX))
            .unwrap_or_default(),
        copy_p99: copies.get(p99).copied().unwrap_or_default(),
        copy_max: copies.last().copied().unwrap_or_default(),
        wall,
        cpu_percent,
    }
}

#[cfg(test)]
mod tests;
