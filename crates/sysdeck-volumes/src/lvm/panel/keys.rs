//! What each key does in the tab, depending on the line the cursor is on.

use crossterm::event::KeyCode;
use rust_i18n::t;

use super::{
    LvmPanel,
    forms::{Form, Outcome},
};
use crate::{
    candidates::offered,
    confirm::{Answer, Confirm},
    lvm::{
        model::{Lv, Pv, Row, Vg},
        storage::{Action, GroupGuard, Trouble, VolumeGuard},
    },
};

/// What a trouble says, in the words of the user.
pub fn words(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoService => t!("no_udisks").into_owned(),
        Trouble::Other(text) => text.clone(),
    }
}

/// What the cursor is on, copied so that the panel can be changed.
enum Target {
    Group(Vg),
    Volume(Vg, Lv),
    Device(Vg, Pv),
}

impl LvmPanel {
    pub(super) fn press(&mut self, code: KeyCode) {
        if self.form.is_some() {
            self.answer_form(code);
            return;
        }
        if self.confirm.is_some() {
            self.answer_confirm(code);
            return;
        }
        self.notice = None;
        self.info = None;
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::Char('n') => self.open_new_group(),
            KeyCode::Char(key) => self.act_on_line(key),
            _ => {}
        }
    }

    fn target(&self) -> Option<Target> {
        let snapshot = self.snapshot()?;
        Some(match self.current()? {
            Row::Group(g) => Target::Group(snapshot.groups.get(g)?.clone()),
            Row::Volume(g, v) => {
                let group = snapshot.groups.get(g)?;
                Target::Volume(group.clone(), group.volumes.get(v)?.clone())
            }
            Row::Device(g, d) => {
                let group = snapshot.groups.get(g)?;
                Target::Device(group.clone(), group.devices.get(d)?.clone())
            }
        })
    }

    fn act_on_line(&mut self, key: char) {
        match (self.target(), key) {
            (Some(Target::Group(group)), 'a') => self.open_add_device(&group),
            (Some(Target::Group(group)), 'v') => {
                self.form = Some(Form::new_volume(&group.path, group.free))
            }
            (Some(Target::Group(group)), 'x') => self.ask_delete_group(&group),
            (Some(Target::Volume(_, lv)), 's') => self.toggle_volume(&lv),
            (Some(Target::Volume(group, lv)), 'z') => self.open_grow(&group, &lv),
            (Some(Target::Volume(group, lv)), 'p') => self.open_snapshot(&group, &lv),
            (Some(Target::Volume(_, lv)), 'x') => self.ask_delete_volume(&lv),
            (Some(Target::Device(group, pv)), 'r') => self.ask_remove_device(&group, &pv),
            (Some(Target::Device(group, pv)), 'm') => self.ask_empty_device(&group, &pv),
            _ => {}
        }
    }

    fn answer_form(&mut self, code: KeyCode) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            Outcome::Open => {}
            Outcome::Cancelled => self.form = None,
            Outcome::Send(action) => {
                self.form = None;
                self.send(action);
            }
            Outcome::Confirm(confirm) => {
                self.form = None;
                self.confirm = Some(confirm);
            }
        }
    }

    fn answer_confirm(&mut self, code: KeyCode) {
        let Some(confirm) = self.confirm.as_mut() else {
            return;
        };
        match confirm.handle_key(code) {
            Answer::Open => {}
            Answer::Cancelled => self.confirm = None,
            Answer::Wrong => {
                self.confirm = None;
                self.notice = Some(t!("confirm_wrong").into_owned());
            }
            Answer::Send(action) => {
                self.confirm = None;
                self.send(action);
            }
        }
    }

    fn open_new_group(&mut self) {
        let candidates = self
            .snapshot()
            .map(|s| offered(&s.blocks))
            .unwrap_or_default();
        if candidates.is_empty() {
            self.notice = Some(t!("no_free_devices").into_owned());
        } else {
            self.form = Some(Form::new_group(candidates));
        }
    }

    fn open_add_device(&mut self, group: &Vg) {
        let candidates = self
            .snapshot()
            .map(|s| offered(&s.blocks))
            .unwrap_or_default();
        if candidates.is_empty() {
            self.notice = Some(t!("no_free_devices").into_owned());
        } else {
            self.form = Some(Form::add_device(&group.path, candidates));
        }
    }

    fn only_plain(&mut self, lv: &Lv) -> bool {
        if !lv.is_plain() {
            self.notice = Some(t!("only_plain").into_owned());
        }
        lv.is_plain()
    }

    fn toggle_volume(&mut self, lv: &Lv) {
        if !self.only_plain(lv) {
            return;
        }
        if lv.active {
            let question = t!("confirm_deactivate", name = &lv.name).into_owned();
            let action = Action::Deactivate {
                volume: lv.path.clone(),
            };
            self.confirm = Some(Confirm::yes(question, action));
        } else {
            self.send(Action::Activate {
                volume: lv.path.clone(),
            });
        }
    }

    fn open_grow(&mut self, group: &Vg, lv: &Lv) {
        if !self.only_plain(lv) {
            return;
        }
        let has_filesystem = self
            .snapshot()
            .and_then(|s| lv.face.as_ref().and_then(|face| s.blocks.get(face)))
            .is_some_and(|block| block.id_usage == "filesystem");
        let filesystem = lv.face.clone().filter(|_| has_filesystem);
        let guard = VolumeGuard {
            uuid: lv.uuid.clone(),
        };
        self.form = Some(Form::grow(&lv.path, guard, filesystem, lv.size, group.free));
    }

    fn open_snapshot(&mut self, group: &Vg, lv: &Lv) {
        if self.only_plain(lv) {
            self.form = Some(Form::snapshot(&lv.path, group.free));
        }
    }

    fn ask_delete_group(&mut self, group: &Vg) {
        let question = t!(
            "confirm_delete_group",
            name = &group.name,
            devices = group.devices.len()
        );
        let action = Action::DeleteGroup {
            group: group.path.clone(),
            guard: GroupGuard {
                uuid: group.uuid.clone(),
            },
        };
        self.confirm = Some(Confirm::typed(group.name.clone(), action, &question));
    }

    fn ask_delete_volume(&mut self, lv: &Lv) {
        if !self.only_plain(lv) {
            return;
        }
        let question = t!("confirm_delete_volume", name = &lv.name);
        let action = Action::DeleteVolume {
            volume: lv.path.clone(),
            guard: VolumeGuard {
                uuid: lv.uuid.clone(),
            },
        };
        self.confirm = Some(Confirm::typed(lv.name.clone(), action, &question));
    }

    fn ask_remove_device(&mut self, group: &Vg, pv: &Pv) {
        let question = t!("confirm_remove_device", device = &pv.device).into_owned();
        let action = Action::RemoveDevice {
            group: group.path.clone(),
            block: pv.block.clone(),
        };
        self.confirm = Some(Confirm::yes(question, action));
    }

    fn ask_empty_device(&mut self, group: &Vg, pv: &Pv) {
        let question = t!("confirm_empty_device", device = &pv.device).into_owned();
        let action = Action::EmptyDevice {
            group: group.path.clone(),
            block: pv.block.clone(),
        };
        self.confirm = Some(Confirm::yes(question, action));
    }
}
