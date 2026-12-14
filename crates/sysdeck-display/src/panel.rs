//! The Display panel's state and keys. Drawing is in [`crate::draw`].

use std::borrow::Cow;

use crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Load, PanelView, Shortcut, ShortcutGroup};
use tokio::sync::mpsc;

use crate::{
    ID,
    bus::Command,
    color::Color,
    draw,
    job::{self, Message},
    model::Device,
    screens::{self, state::Screens},
};

/// Commands that can wait for the job. A person does not press keys faster than logind answers,
/// so a full queue is a sign that something is stuck.
const QUEUED_COMMANDS: usize = 8;

pub struct DisplayPanel {
    pub(crate) status: Load<Vec<Device>, String>,
    /// The row the cursor is on: the lights first, then the monitors.
    pub(crate) selected: usize,
    /// Commands sent and not answered yet.
    pub(crate) pending: usize,
    /// The system is configured by a declarative file (NixOS), told by `/etc/NIXOS`.
    pub(crate) declarative: bool,
    pub(crate) notice: Option<String>,
    pub(crate) screens: Screens,
    pub(crate) color: Color,
    commands: mpsc::Sender<Command>,
    /// The other end of `commands`, until the job takes it when the panel is first shown.
    pub(crate) waiting: Option<mpsc::Receiver<Command>>,
}

impl Default for DisplayPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayPanel {
    pub fn new() -> Self {
        let (commands, waiting) = mpsc::channel(QUEUED_COMMANDS);
        Self {
            status: Load::Idle,
            selected: 0,
            pending: 0,
            declarative: std::path::Path::new("/etc/NIXOS").exists(),
            notice: None,
            screens: Screens::new(screens::of_session()),
            // Tests must not write the file of the one who runs them.
            color: if cfg!(test) {
                Color::at(None)
            } else {
                Color::new()
            },
            commands,
            waiting: Some(waiting),
        }
    }

    pub(crate) fn devices(&self) -> &[Device] {
        match &self.status {
            Load::Ready(devices) => devices,
            _ => &[],
        }
    }

    fn step(&mut self, delta: isize) {
        let rows = self.devices().len() + self.screens.list.len();
        let last = rows.saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    /// The names of the monitors there are, which the color has a profile for each of.
    fn monitor_names(&self) -> Vec<String> {
        self.screens.list.iter().map(|s| s.name.clone()).collect()
    }

    /// The monitor under the cursor, if it is on one.
    pub(crate) fn monitor(&self) -> Option<usize> {
        let at = self.selected.checked_sub(self.devices().len())?;
        (at < self.screens.list.len()).then_some(at)
    }

    /// Sets the light under the cursor to the value `choose` gives for it. The panel shows it at
    /// once and the next reading says what really happened.
    fn set(&mut self, choose: impl Fn(&Device) -> u32) {
        let Some(device) = self.devices().get(self.selected).cloned() else {
            return;
        };
        let value = choose(&device);
        if value == device.value {
            return;
        }
        let command = Command::Set {
            subsystem: device.subsystem,
            name: device.name.clone(),
            value,
        };
        match self.commands.try_send(command) {
            Ok(()) => {
                self.pending += 1;
                self.notice = None;
                if let Load::Ready(devices) = &mut self.status {
                    devices[self.selected].value = value;
                }
            }
            Err(_) => self.notice = Some(t!("busy").into_owned()),
        }
    }
}

impl PanelView for DisplayPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f185}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    /// There is nothing to put in the configuration: systemd saves the brightness when the
    /// machine goes down and puts it back when it starts, keeping it in `/var`.
    fn nixos_note(&self) -> Option<Cow<'static, str>> {
        let something = !self.devices().is_empty() || !self.screens.list.is_empty();
        (self.declarative && something).then(|| t!("nixos_note"))
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_display"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("Enter", t!("key_monitor")),
                Shortcut::new("+ / -", t!("key_step")),
                Shortcut::new("1..9", t!("key_percent")),
                Shortcut::new("0 / m", t!("key_ends")),
                Shortcut::new("Wheel", t!("key_wheel")),
                Shortcut::new("c", t!("key_color")),
                Shortcut::new("r", t!("key_refresh")),
            ],
        )]
    }

    /// The bus and the compositor are only talked to once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        self.color.load();
        let mut jobs: Vec<Job> = self.screens.job().into_iter().collect();
        if let Some(commands) = self.waiting.take() {
            self.status = Load::Loading;
            jobs.push(job::job(commands));
        }
        jobs
    }

    fn captures_text(&self) -> bool {
        self.screens.is_busy() || self.color.is_open()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.color.is_open() {
            let names = self.monitor_names();
            self.color.key(code, &names);
            return vec![];
        }
        if self.screens.is_busy() {
            self.screens.key(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Enter => {
                if let Some(at) = self.monitor() {
                    self.screens.open(at);
                }
            }
            KeyCode::Char('c') => {
                let names = self.monitor_names();
                self.color.open(&names);
            }
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Char('+' | '=' | ']') | KeyCode::PageUp => self.set(|d| d.stepped(1)),
            KeyCode::Char('-' | '[') | KeyCode::PageDown => self.set(|d| d.stepped(-1)),
            KeyCode::Char('0') => self.set(|d| d.minimum()),
            KeyCode::Char('m' | '*') => self.set(|d| d.max),
            KeyCode::Char(digit @ '1'..='9') => {
                let tenths = digit.to_digit(10).unwrap_or(1);
                self.set(|d| d.at_percent(tenths * 10));
            }
            // A full queue means a reading is already asked for.
            KeyCode::Char('r') => {
                let _ = self.commands.try_send(Command::Refresh);
                self.screens.refresh();
            }
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollUp => self.set(|d| d.stepped(1)),
            MouseEventKind::ScrollDown => self.set(|d| d.stepped(-1)),
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let message = match message.downcast::<screens::job::Message>() {
            Ok(about_monitors) => return self.screens.apply(*about_monitors),
            Err(other) => other,
        };
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Devices(devices) => {
                let rows = devices.len() + self.screens.list.len();
                self.selected = self.selected.min(rows.saturating_sub(1));
                self.status = Load::Ready(devices);
            }
            Message::Done(result) => {
                self.pending = self.pending.saturating_sub(1);
                if let Err(reason) = result {
                    self.notice = Some(t!("failed_set", error = reason).into_owned());
                }
            }
            Message::Unavailable(reason) => self.status = Load::Failed(reason),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
    }
}

#[cfg(test)]
mod tests;
