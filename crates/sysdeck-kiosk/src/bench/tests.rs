use super::*;

/// A screen that remembers what it was asked to show.
struct Fake {
    size: (u32, u32),
    shown: Vec<Vec<Rect>>,
    fail_at: Option<usize>,
}

impl Fake {
    fn new(size: (u32, u32)) -> Self {
        Self {
            size,
            shown: Vec::new(),
            fail_at: None,
        }
    }
}

impl Screen for Fake {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn refresh_hz(&self) -> u32 {
        60
    }

    fn present(&mut self, _: &[u8], _: usize, damage: &[Rect]) -> io::Result<Duration> {
        if self.fail_at == Some(self.shown.len()) {
            return Err(io::Error::other("the card went away"));
        }
        self.shown.push(damage.to_vec());
        Ok(Duration::from_micros(100))
    }
}

const SHORT: Duration = Duration::from_millis(40);

#[test]
fn the_scenarios_have_names() {
    assert_eq!(Scenario::parse("blink"), Some(Scenario::Blink));
    assert_eq!(Scenario::parse("cursor"), Some(Scenario::Cursor));
    assert_eq!(Scenario::parse("full"), Some(Scenario::Full));
    assert_eq!(Scenario::parse("other"), None);
}

#[test]
fn the_damage_of_each_scenario() {
    let size = (1920, 1080);
    assert_eq!(rect_for(Scenario::Full, size, 3), Rect::full(size));
    let blink = rect_for(Scenario::Blink, size, 3);
    assert_eq!(
        blink,
        Rect {
            x: 960,
            y: 540,
            w: 12,
            h: 24
        }
    );
    let cursor = rect_for(Scenario::Cursor, size, 3);
    assert_eq!(
        cursor,
        Rect {
            x: 12,
            y: 540,
            w: 12,
            h: 24
        }
    );
}

#[test]
fn the_cursor_stays_inside_the_screen() {
    let size = (100, 50);
    for frame in 0..=255u8 {
        assert!(rect_for(Scenario::Cursor, size, frame).x < size.0);
    }
}

#[test]
fn painting_changes_only_the_rectangle() {
    let mut picture = vec![0u8; 16 * 3];
    paint(
        &mut picture,
        16,
        (4, 3),
        Rect {
            x: 1,
            y: 1,
            w: 1,
            h: 1,
        },
        9,
    );
    assert_eq!(picture.iter().filter(|b| **b == 9).count(), BYTES_PER_PIXEL);
    assert_eq!(picture.get(16 + 4), Some(&9));
}

#[test]
fn a_full_run_shows_the_whole_picture_each_frame() {
    let mut screen = Fake::new((64, 32));
    let report = run(&mut screen, Scenario::Full, SHORT, Duration::ZERO)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert!(report.frames > 0);
    assert_eq!(report.frames.saturating_add(1), screen.shown.len());
    assert_eq!(screen.shown.first(), Some(&vec![Rect::full((64, 32))]));
    assert!(
        screen
            .shown
            .iter()
            .all(|d| d == &vec![Rect::full((64, 32))])
    );
    assert!(report.wall >= SHORT);
    assert_eq!(report.size, (64, 32));
    assert_eq!(report.refresh_hz, 60);
}

#[test]
fn a_blink_run_waits_between_frames() {
    let mut screen = Fake::new((64, 32));
    let pause = Duration::from_millis(15);
    let report =
        run(&mut screen, Scenario::Blink, SHORT, pause).unwrap_or_else(|e| unreachable!("{e}"));
    assert!(report.frames >= 1);
    assert!(report.frames <= 3, "{} frames", report.frames);
}

#[test]
fn a_card_that_fails_ends_the_run_with_the_error() {
    let mut screen = Fake::new((64, 32));
    screen.fail_at = Some(3);
    let result = run(
        &mut screen,
        Scenario::Cursor,
        Duration::from_secs(5),
        Duration::ZERO,
    );
    assert!(result.is_err());
    assert_eq!(screen.shown.len(), 3);
}

#[test]
fn the_cpu_share_is_ticks_over_wall_time() {
    assert!((cpu_percent(100, Duration::from_secs(10)) - 10.0).abs() < 1e-9);
    assert!((cpu_percent(50, Duration::from_secs(1)) - 50.0).abs() < 1e-9);
    assert!(cpu_percent(0, Duration::from_secs(1)).abs() < 1e-9);
}

#[test]
fn the_summary_orders_and_counts() {
    let screen = Fake::new((10, 10));
    let copies: Vec<Duration> = (1..=100u64).rev().map(Duration::from_micros).collect();
    let report = summary(
        Scenario::Cursor,
        &screen,
        copies,
        Duration::from_secs(1),
        None,
    );
    assert_eq!(report.frames, 100);
    assert_eq!(report.copy_max, Duration::from_micros(100));
    assert_eq!(report.copy_p99, Duration::from_micros(100));
    assert_eq!(report.copy_mean, Duration::from_nanos(50_500));
    let few = summary(
        Scenario::Blink,
        &screen,
        vec![Duration::from_micros(7)],
        SHORT,
        None,
    );
    assert_eq!(few.copy_p99, Duration::from_micros(7));
    let none = summary(Scenario::Blink, &screen, Vec::new(), SHORT, None);
    assert_eq!((none.frames, none.copy_max), (0, Duration::ZERO));
}
