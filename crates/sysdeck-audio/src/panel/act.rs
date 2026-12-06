//! The keys that change something: volume, mute, the default, and a card's profile.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::{AudioPanel, Pending, Row};
use crate::{
    model::{STEP, Snapshot, Target, at_percent, percent},
    sound::Action,
};

impl AudioPanel {
    pub(super) fn press(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.page(true),
            KeyCode::PageUp => self.page(false),
            KeyCode::Home => self.jump(false),
            KeyCode::End => self.jump(true),
            KeyCode::Char('+' | '=' | ']') => self.nudge(i64::from(STEP)),
            KeyCode::Char('-' | '[') => self.nudge(-i64::from(STEP)),
            KeyCode::Char(c @ '1'..='9') => self.level(u32::from(c) - u32::from('0')),
            KeyCode::Char('0') => self.level(10),
            KeyCode::Char('m') => self.toggle_mute(),
            KeyCode::Enter | KeyCode::Char('d') => self.make_default(),
            KeyCode::Char('p') => self.ask_profile(),
            _ => {}
        }
    }

    /// What the cursor is on, if it has a volume: where to send it and what it is now.
    fn adjustable(&self) -> Option<(Target, Vec<u32>)> {
        match self.current()? {
            Row::Device(d) => Some((d.target(), d.volume.clone())),
            Row::Stream(s) => Some((Target::Stream(s.index), s.volume.clone())),
            Row::Card(_) => None,
        }
    }

    /// Moves the volume by `by` percent, from the nearest multiple of the step in that
    /// direction, so a level that is not one lands on one at the first press.
    fn nudge(&mut self, by: i64) {
        let Some((_, raw)) = self.adjustable() else {
            return;
        };
        let (now, step) = (i64::from(percent(&raw)), i64::from(STEP));
        let to = if by > 0 {
            (now / step + 1) * step
        } else {
            (now - 1).div_euclid(step) * step
        };
        self.set_level(u32::try_from(to.max(0)).unwrap_or(0));
    }

    /// `tens` is 1 to 10: ten to a hundred percent.
    fn level(&mut self, tens: u32) {
        self.set_level(tens * 10);
    }

    fn set_level(&mut self, percent: u32) {
        let Some((target, raw)) = self.adjustable() else {
            return;
        };
        let raw = at_percent(&raw, percent);
        if self.send(Action::Volume {
            target,
            raw: raw.clone(),
        }) {
            self.remember_volume(target, &raw);
        }
    }

    fn toggle_mute(&mut self) {
        let (target, muted) = match self.current() {
            Some(Row::Device(d)) => (d.target(), !d.muted),
            Some(Row::Stream(s)) => (Target::Stream(s.index), !s.muted),
            _ => return,
        };
        if self.send(Action::Mute { target, muted })
            && let Some(snapshot) = self.snapshot.as_mut()
        {
            set_muted(snapshot, target, muted);
        }
    }

    fn make_default(&mut self) {
        if let Some(Row::Device(d)) = self.current() {
            let action = Action::Default {
                output: d.output,
                id: d.id.clone(),
            };
            self.send(action);
        }
    }

    /// Changing a card's profile can cut off what is playing, so it asks first.
    fn ask_profile(&mut self) {
        let Some(Row::Card(card)) = self.current() else {
            return;
        };
        let Some(next) = card.next_profile() else {
            self.notice = Some((t!("no_other_profile").into_owned(), false));
            return;
        };
        self.pending = Some(Pending {
            question: t!("profile_question", card = card.label, profile = next.label).into_owned(),
            action: Action::Profile {
                card: card.index,
                profile: next.name.clone(),
            },
        });
    }

    pub(super) fn answer(&mut self, code: KeyCode) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if matches!(code, KeyCode::Char('y' | 'Y')) {
            self.send(pending.action);
        }
    }

    /// Shows the new volume at once; the next reading says what the server did with it.
    fn remember_volume(&mut self, target: Target, raw: &[u32]) {
        let Some(snapshot) = self.snapshot.as_mut() else {
            return;
        };
        match target {
            Target::Output(i) | Target::Input(i) => {
                let output = matches!(target, Target::Output(_));
                for d in &mut snapshot.devices {
                    if d.index == i && d.output == output {
                        d.volume = raw.to_vec();
                    }
                }
            }
            Target::Stream(i) => {
                for s in snapshot.streams.iter_mut().filter(|s| s.index == i) {
                    s.volume = raw.to_vec();
                }
            }
        }
    }
}

fn set_muted(snapshot: &mut Snapshot, target: Target, muted: bool) {
    match target {
        Target::Output(i) | Target::Input(i) => {
            let output = matches!(target, Target::Output(_));
            for d in &mut snapshot.devices {
                if d.index == i && d.output == output {
                    d.muted = muted;
                }
            }
        }
        Target::Stream(i) => {
            for s in snapshot.streams.iter_mut().filter(|s| s.index == i) {
                s.muted = muted;
            }
        }
    }
}
