//! The panel as the shell sees it: its name, its keys, its mouse and what it draws.

use super::*;

impl PanelView for PowerPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f0e7}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn nixos(&self) -> Option<String> {
        match &self.proposed {
            Some(dropin) => Some(crate::logind_form::nixos(dropin)),
            None => crate::nixos::config(self.snapshot()?, self.declarative),
        }
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_power"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("Enter/Space/l", t!("key_use")),
                Shortcut::new("Click", t!("key_click")),
                Shortcut::new("r", t!("key_refresh")),
                Shortcut::new("i", t!("key_session")),
                Shortcut::new("I", t!("key_logind")),
                Shortcut::new("A", t!("key_auto")),
                Shortcut::new("n / e / x", t!("key_profiles")),
                Shortcut::new("R", t!("key_scheduler_restart")),
                Shortcut::new("X", t!("key_scheduler_stop")),
            ],
        )]
    }

    /// The bus is only talked to once someone looks at the panel.
    fn on_open(&mut self) -> Vec<Job> {
        let Some(commands) = self.waiting.take() else {
            return vec![];
        };
        self.status = Load::Loading;
        vec![job::job(commands)]
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.session.is_some() {
            self.type_in_session_form(code);
            return vec![];
        }
        if self.form.is_some() {
            self.type_in_form(code);
            return vec![];
        }
        if self.asking.is_some() {
            self.answer(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Char('n') => self.new_profile(),
            KeyCode::Char('e') => self.edit_profile(),
            KeyCode::Char('x') => self.delete_profile(),
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Home => self.selected = self.rows().first().cloned(),
            KeyCode::End => self.selected = self.rows().last().cloned(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ' | 'l') => self.choose(),
            KeyCode::Char('r') => self.send(Command::Refresh),
            KeyCode::Char('i') => self.send(Command::ReadSession),
            KeyCode::Char('I') => self.send(Command::ReadLogind),
            KeyCode::Char('A') => self.toggle_auto(),
            KeyCode::Char('R') => self.scheduler_unit(UnitAction::Restart),
            KeyCode::Char('X') => self.scheduler_unit(UnitAction::Stop),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown => self.step(1),
            MouseEventKind::ScrollUp => self.step(-1),
            MouseEventKind::Down(MouseButton::Left) => {
                self.click(Position::new(mouse.column, mouse.row))
            }
            _ => {}
        }
        vec![]
    }

    fn apply(&mut self, message: sysdeck_panel::Message) {
        let Ok(message) = message.downcast::<Message>() else {
            return;
        };
        match *message {
            Message::Snapshot(Ok(snapshot)) => {
                // "No unit" was true when the key was pressed; if this reading found one
                // (the scheduler had just restarted), the notice is stale.
                let found = snapshot
                    .scheduler
                    .as_ref()
                    .is_some_and(|s| s.unit.is_some());
                if found && self.notice.as_deref() == Some(t!("scheduler_no_unit").as_ref()) {
                    self.notice = None;
                }
                self.status = Load::Ready(snapshot);
            }
            Message::Snapshot(Err(failure)) => self.status = Load::Failed(failure),
            Message::Done(result) => self.finish(result),
            Message::Auto(on) => self.auto = on,
            Message::Profiles(mine) => self.mine = mine,
            Message::Session(session) => self.open_session_form(session),
            Message::Logind(system) => self.open_logind_form(system),
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(open) = &self.form {
            open.draw(frame, area);
        }
        if let Some(open) = &self.session {
            open.form().draw(frame, area);
        }
    }

    /// While a form or a question is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.form.is_some() || self.session.is_some() || self.asking.is_some()
    }
}
