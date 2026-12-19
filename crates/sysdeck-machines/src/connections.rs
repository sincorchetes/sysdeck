//! The two connections of libvirt, each with the panel that shows it. They are never mixed: the
//! list, the cursor, the detail and the question of a force off belong to one connection, and a
//! key (`c`) changes which one is on screen (`docs/design/machines.md`, "Session first").

use crate::{ID, panel::MachinesPanel, work::Tagged};
use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use std::{borrow::Cow, sync::Arc};
use sysdeck_libvirt::Hypervisor;
use sysdeck_machine_spec::Connection;
use sysdeck_panel::{Focus, Job, Message, PanelView, Shortcut, ShortcutGroup};

pub struct Machines {
    session: MachinesPanel,
    system: MachinesPanel,
    /// Which of the two is on screen: the session one first, as the record says.
    shown: Connection,
}

impl Machines {
    pub fn new(session: Arc<dyn Hypervisor>, system: Arc<dyn Hypervisor>) -> Self {
        let mut machines = Self {
            session: MachinesPanel::new(session),
            system: MachinesPanel::new(system),
            shown: Connection::Session,
        };
        machines.system.set_live(false);
        machines
    }

    fn active(&self) -> &MachinesPanel {
        match self.shown {
            Connection::Session => &self.session,
            Connection::System => &self.system,
        }
    }

    fn active_mut(&mut self) -> &mut MachinesPanel {
        match self.shown {
            Connection::Session => &mut self.session,
            Connection::System => &mut self.system,
        }
    }

    /// The other connection takes the screen. The one that leaves stops being read (its poll
    /// ends), and the one that arrives starts its own.
    fn switch(&mut self) -> Vec<Job> {
        self.active_mut().set_live(false);
        self.shown = match self.shown {
            Connection::Session => Connection::System,
            Connection::System => Connection::Session,
        };
        self.active_mut().set_live(true);
        self.active_mut().on_open()
    }
}

impl PanelView for Machines {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f2d2}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        let mut groups = self.active().shortcuts();
        if let Some(group) = groups.first_mut() {
            group
                .shortcuts
                .push(Shortcut::new("c", t!("key_connection")));
        }
        groups
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.active_mut().on_open()
    }

    fn captures_text(&self) -> bool {
        self.active().captures_text()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        let asking = self.active().captures_text();
        if focus == Focus::Work && !asking && code == KeyCode::Char('c') {
            return self.switch();
        }
        self.active_mut().handle_key(code, focus)
    }

    /// An answer goes to the connection it was asked of, whichever is on screen now: a slow
    /// answer of the one that was left must not end up in the other.
    fn apply(&mut self, message: Message) {
        let Ok(tagged) = message.downcast::<Tagged>() else {
            return;
        };
        let Tagged { connection, reply } = *tagged;
        let panel = match connection {
            Connection::Session => &mut self.session,
            Connection::System => &mut self.system,
        };
        panel.apply(Box::new(reply));
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.active_mut().draw(frame, area);
    }
}

#[cfg(test)]
mod tests;
