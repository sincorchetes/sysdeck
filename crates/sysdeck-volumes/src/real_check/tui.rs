//! The panel driven as the terminal drives it: keys go in, the screen comes out, and the jobs
//! the panel asks for run, as the shell of `sysdeck` does. Only the public API of the panel is
//! used, so what is checked is what a person at the keyboard gets.

use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, Job, PanelView, Update};
use tokio::{sync::mpsc, time::timeout};

use super::Report;

const WIDTH: u16 = 150;
const HEIGHT: u16 = 45;
/// How long a screen may stay as it is before it is taken to be settled.
const QUIET: Duration = Duration::from_millis(250);

pub struct Tui {
    panel: Box<dyn PanelView>,
    tx: mpsc::Sender<Update>,
    rx: mpsc::Receiver<Update>,
}

impl Tui {
    /// The Volumes panel, as the shell opens it.
    pub fn open() -> Self {
        let (tx, rx) = mpsc::channel(256);
        let mut tui = Self {
            panel: crate::panel(),
            tx,
            rx,
        };
        let jobs = tui.panel.on_open();
        tui.run(jobs);
        tui
    }

    fn run(&self, jobs: Vec<Job>) {
        for job in jobs {
            tokio::spawn(job.into_future(self.tx.clone()));
        }
    }

    pub fn press(&mut self, code: KeyCode) {
        let jobs = self.panel.handle_key(code, Focus::Work);
        self.run(jobs);
    }

    pub fn press_n(&mut self, code: KeyCode, times: usize) {
        (0..times).for_each(|_| self.press(code));
    }

    pub fn text(&mut self, text: &str) {
        text.chars().for_each(|c| self.press(KeyCode::Char(c)));
    }

    /// What the jobs have said, given to the panel, until they are quiet.
    pub async fn pump(&mut self) {
        while let Ok(Some(update)) = timeout(QUIET, self.rx.recv()).await {
            self.panel.apply_to(update.panel, update.message);
        }
    }

    pub fn screen(&mut self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).expect("a screen");
        terminal
            .draw(|f| self.panel.draw(f, f.area()))
            .expect("it draws");
        let buffer = terminal.backend().buffer();
        (0..HEIGHT)
            .map(|y| {
                (0..WIDTH)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .map(|line| line.trim_end().to_owned())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Waits up to `seconds` for the screen to say `needle`.
    pub async fn wait_for(&mut self, needle: &str, seconds: u64) -> bool {
        self.wait(seconds, |screen| screen.contains(needle)).await
    }

    pub async fn wait_gone(&mut self, needle: &str, seconds: u64) -> bool {
        self.wait(seconds, |screen| !screen.contains(needle)).await
    }

    async fn wait(&mut self, seconds: u64, done: impl Fn(&str) -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(seconds);
        loop {
            self.pump().await;
            if done(&self.screen()) {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
        }
    }

    /// Moves the cursor down the list until the line it marks is one `wanted` says yes to.
    pub async fn move_to(&mut self, wanted: impl Fn(&str) -> bool) -> bool {
        for _ in 0..60 {
            self.pump().await;
            let screen = self.screen();
            if screen
                .lines()
                .any(|line| line.contains('\u{25b8}') && wanted(line))
            {
                return true;
            }
            self.press(KeyCode::Char('j'));
        }
        false
    }

    /// A step that is to show `needle`; the screen is written down when it does not.
    pub async fn expect(&mut self, report: &mut Report, name: &str, needle: &str) -> bool {
        let seen = self.wait_for(needle, 25).await;
        self.report(report, name, seen, needle)
    }

    pub async fn expect_gone(&mut self, report: &mut Report, name: &str, needle: &str) -> bool {
        let gone = self.wait_gone(needle, 25).await;
        self.report(report, name, gone, needle)
    }

    fn report(&mut self, report: &mut Report, name: &str, ok: bool, needle: &str) -> bool {
        let screen = if ok {
            String::new()
        } else {
            format!("\n{}", self.screen())
        };
        report.check(
            name,
            ok,
            format!("the screen did not change as `{needle}`{screen}"),
        );
        ok
    }
}
