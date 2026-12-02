//! The Sensors panel's state and keys. Drawing is in [`crate::draw`].

use std::{borrow::Cow, sync::Arc};

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::fan::{Fan, MIN_PERCENT};
use sysdeck_panel::{
    Focus, Job, LineForm, LineOutcome, PanelView, Scroll, Shortcut, ShortcutGroup,
};
use tokio::sync::mpsc;

use crate::{
    ID,
    control::{Bus, FanControl},
    draw,
    history::History,
    job::{self, Command, Message},
    model::{Kind, Sensor, Snapshot},
    sysfs::{Source, Sysfs},
};

/// Rows a page key moves.
const PAGE: isize = 10;
/// Commands that can wait for the job: a person does not press keys faster than a fan answers.
const QUEUED_COMMANDS: usize = 8;

pub struct SensorsPanel {
    source: Arc<dyn Source>,
    fans: Arc<dyn FanControl>,
    started: bool,
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) history: History,
    /// Only the sensors of this kind are shown, when set.
    pub(crate) filter: Option<Kind>,
    /// The sensor the cursor is on, by its id, so that it stays on it as the readings come.
    selected: Option<String>,
    /// Readings that come while paused are dropped, so the graphs stand still.
    pub(crate) paused: bool,
    pub(crate) scroll: Scroll,
    /// The box where the speed of a fan is typed, with the fan it is for.
    pub(crate) form: Option<(String, LineForm)>,
    /// What the last command said, and whether it went well.
    pub(crate) notice: Option<(String, bool)>,
    commands: mpsc::Sender<Command>,
    waiting: Option<mpsc::Receiver<Command>>,
}

impl Default for SensorsPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl SensorsPanel {
    pub fn new() -> Self {
        Self::with(Arc::new(Sysfs::default()), Arc::new(Bus::default()))
    }

    #[cfg(test)]
    pub(crate) fn reading(source: Arc<dyn Source>) -> Self {
        Self::with(source, Arc::new(Bus::default()))
    }

    pub(crate) fn with(source: Arc<dyn Source>, fans: Arc<dyn FanControl>) -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            source,
            fans,
            started: false,
            snapshot: None,
            history: History::default(),
            filter: None,
            selected: None,
            paused: false,
            scroll: Scroll::default(),
            form: None,
            notice: None,
            commands,
            waiting: Some(waiting),
        }
    }

    pub(crate) fn visible(&self) -> Vec<&Sensor> {
        self.snapshot.as_ref().map_or(vec![], |s| {
            s.sensors
                .iter()
                .filter(|x| self.filter.is_none_or(|k| k == x.kind))
                .collect()
        })
    }

    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_deref();
        self.visible()
            .iter()
            .position(|s| Some(s.id.as_str()) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<&Sensor> {
        self.visible().get(self.cursor()).copied()
    }

    /// The fan the sensor under the cursor is the speed of, if the machine lets it be controlled:
    /// the sensor `hwmon3/fan1` and the fan on chip `hwmon3`, number 1, are the same fan.
    pub(crate) fn fan(&self) -> Option<&Fan> {
        let (hwmon, name) = self
            .current()
            .filter(|s| s.kind == Kind::Fan)?
            .id
            .split_once('/')?;
        let index: u32 = name.strip_prefix("fan")?.parse().ok()?;
        self.snapshot
            .as_ref()?
            .fans
            .iter()
            .find(|f| f.hwmon == hwmon && f.index == index)
    }

    fn step(&mut self, delta: isize) {
        let ids: Vec<String> = self.visible().iter().map(|s| s.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(ids.len() - 1);
        self.selected = Some(ids[to].clone());
    }

    /// The next kind to show, going round and ending with all of them.
    fn next_filter(&mut self) {
        let at = self
            .filter
            .and_then(|k| Kind::ALL.iter().position(|x| *x == k));
        self.filter = match at {
            None if self.filter.is_none() => Some(Kind::ALL[0]),
            Some(i) if i + 1 < Kind::ALL.len() => Some(Kind::ALL[i + 1]),
            _ => None,
        };
    }

    /// Opens the box for the speed of the fan under the cursor.
    fn ask_speed(&mut self) {
        let Some(fan) = self.fan() else {
            self.notice = Some((t!("no_fan_control").into_owned(), false));
            return;
        };
        let label = self.current().map(|s| s.label.clone()).unwrap_or_default();
        let question = t!("fan_question", fan = label, min = MIN_PERCENT);
        self.form = Some((fan.id.clone(), LineForm::new(t!("fan_title"), question)));
    }

    /// A key while the box is open.
    fn type_in(&mut self, code: KeyCode) {
        let Some((fan, form)) = self.form.as_mut() else {
            return;
        };
        let fan = fan.clone();
        match form.handle_key(code) {
            LineOutcome::Open => {}
            LineOutcome::Cancelled => self.form = None,
            LineOutcome::Submit(text) => {
                self.form = None;
                self.order(fan, &text);
            }
        }
    }

    /// What was typed: a speed in percent, or `auto` to give the fan back to the chip.
    fn order(&mut self, fan: String, text: &str) {
        let command = if matches!(text.to_lowercase().as_str(), "auto" | "a") {
            Command::Release { fan }
        } else {
            match text.trim_end_matches('%').trim().parse::<u8>() {
                Ok(percent) if (MIN_PERCENT..=100).contains(&percent) => {
                    Command::Speed { fan, percent }
                }
                _ => {
                    self.notice = Some((t!("fan_range", min = MIN_PERCENT).into_owned(), false));
                    return;
                }
            }
        };
        if self.commands.try_send(command).is_err() {
            self.notice = Some((t!("busy").into_owned(), false));
        }
    }
}

impl PanelView for SensorsPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f2c9}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_sensors"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("f", t!("key_filter")),
                Shortcut::new("p", t!("key_pause")),
                Shortcut::new("c", t!("key_fan")),
            ],
        )]
    }

    /// Nothing is read until someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        if std::mem::replace(&mut self.started, true) {
            return vec![];
        }
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        vec![job::job(
            Arc::clone(&self.source),
            Arc::clone(&self.fans),
            commands,
        )]
    }

    /// While the box for a speed is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.form.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.form.is_some() {
            self.type_in(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('f') => self.next_filter(),
            KeyCode::Char('p') => self.paused = !self.paused,
            KeyCode::Char('c') => self.ask_speed(),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(3),
            MouseEventKind::ScrollUp => self.step(-3),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Snapshot(snapshot) => {
                if !self.paused {
                    self.history.push(&snapshot);
                    self.snapshot = Some(snapshot);
                }
            }
            Message::Done(Ok(())) => self.notice = Some((t!("fan_done").into_owned(), true)),
            Message::Done(Err(reason)) => {
                self.notice = Some((t!("fan_failed", error = reason).into_owned(), false));
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some((_, form)) = &self.form {
            form.draw(frame, area);
        }
    }
}

#[cfg(test)]
mod tests;
