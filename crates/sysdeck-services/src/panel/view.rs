//! The panel as the shell sees it: its name, its keys, its mouse and what it draws.

use super::*;

impl PanelView for ServicesPanel {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f085}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help")
    }

    fn nixos(&self) -> Option<String> {
        self.nixos_of_selection()
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![ShortcutGroup::new(
            t!("keys_services"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("u", t!("key_scope")),
                Shortcut::new("f", t!("key_filter")),
                Shortcut::new("/", t!("key_search")),
                Shortcut::new("t", t!("key_timers")),
                Shortcut::new("a", t!("key_boot")),
                Shortcut::new("r", t!("key_restart")),
                Shortcut::new("x", t!("key_stop")),
                Shortcut::new("l", t!("key_reload")),
                Shortcut::new("e / d", t!("key_enable")),
                Shortcut::new("m", t!("key_mask")),
                Shortcut::new("n / N", t!("key_new")),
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
        vec![job::job(Arc::clone(&self.systemd), commands)]
    }

    /// While a box or a question is open, every key is part of it.
    fn captures_text(&self) -> bool {
        self.search_form.is_some() || self.pending.is_some() || self.creating.is_some()
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus != Focus::Work {
            return vec![];
        }
        if self.pending.is_some() {
            self.answer(code);
            return vec![];
        }
        if self.creating.is_some() {
            self.type_in_form(code);
            return vec![];
        }
        if self.search_form.is_some() {
            self.type_in(code);
            return vec![];
        }
        self.notice = None;
        match code {
            KeyCode::Char('a') => self.toggle_boot(),
            _ if self.view == View::Boot => self.boot_key(code),
            KeyCode::Char('t') => {
                self.view = match self.view {
                    View::Services => View::Timers,
                    _ => View::Services,
                };
            }
            KeyCode::Char('n') if self.view == View::Timers => self.new_timer(),
            KeyCode::Char('n') => self.new_service(),
            KeyCode::Char('N') => self.new_timer(),
            _ if self.view == View::Timers => {}
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('u') => {
                self.scope = self.scope.next();
                self.selected = None;
            }
            KeyCode::Char('f') => {
                self.show = self.show.next();
                self.selected = None;
            }
            KeyCode::Char('/') => {
                let form = LineForm::new(t!("search_title"), t!("search_question"));
                self.search_form = Some(form.prefilled(&self.search));
            }
            KeyCode::Char('r') => self.control(UnitAction::Restart),
            KeyCode::Char('x') => self.control(UnitAction::Stop),
            KeyCode::Char('l') => self.control(UnitAction::Reload),
            KeyCode::Char('e') => self.enablement(Enablement::Enable),
            KeyCode::Char('d') => self.enablement(Enablement::Disable),
            KeyCode::Char('m') => self.enablement(Enablement::Mask),
            _ => {}
        }
        vec![]
    }

    fn wants_mouse(&self) -> bool {
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        match mouse.kind {
            MouseEventKind::ScrollDown if self.view == View::Boot => self.boot.wheel(KeyCode::Down),
            MouseEventKind::ScrollUp if self.view == View::Boot => self.boot.wheel(KeyCode::Up),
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
            Message::Snapshot(Ok(snapshot)) => {
                self.snapshot = Some(snapshot);
                self.error = None;
            }
            Message::Snapshot(Err(reason)) => self.error = Some(reason),
            Message::Analysis(user, result) => self.boot.take(user, result),
            Message::Done(Ok(None)) => self.notice = Some((t!("done").into_owned(), true)),
            Message::Done(Ok(Some(path))) => {
                self.notice = Some((t!("created", path = path).into_owned(), true));
            }
            Message::Done(Err(reason)) => {
                self.notice = Some((hint(&t!("failed", error = reason)), false));
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw::draw(self, frame, area);
        if let Some(form) = &self.search_form {
            form.draw(frame, area);
        }
        if let Some(creating) = &self.creating {
            creating.form().draw(frame, area);
        }
    }
}
