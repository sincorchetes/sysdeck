//! Making a group and changing who belongs to a group, checked against the same rules as
//! `sysdeck_core::group_file` before anything is sent to `sysdeck-groupd`.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::group_file::{UID_MAX, UID_MIN, changeable, is_powerful, valid_name};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::UsersPanel;
use crate::{
    accounts::Action,
    model::{MAX_MEMBERS, MAX_NAME},
};

const NAME: usize = 0;

fn name_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-')
}

#[derive(Clone)]
struct Entry {
    user: String,
    was_member: bool,
    primary: bool,
}

pub(crate) struct EditingMembers {
    pub group: String,
    original_members: Vec<String>,
    entries: Vec<Entry>,
    pub form: OptionForm,
}

impl EditingMembers {
    fn changes(&self) -> (Vec<String>, Vec<String>) {
        let mut add = Vec::new();
        let mut remove = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
            if entry.primary {
                continue;
            }
            let now = self.form.toggled(i);
            if now && !entry.was_member {
                add.push(entry.user.clone());
            } else if !now && entry.was_member {
                remove.push(entry.user.clone());
            }
        }
        (add, remove)
    }

    fn resulting_members(&self, add: &[String], remove: &[String]) -> Vec<String> {
        let mut out: Vec<String> = self
            .original_members
            .iter()
            .filter(|m| !remove.contains(m))
            .cloned()
            .collect();
        for user in add {
            if !out.contains(user) {
                out.push(user.clone());
            }
        }
        out
    }
}

impl UsersPanel {
    pub(super) fn new_group(&mut self) {
        if self.snapshot.is_none() {
            return;
        }
        let rows = vec![OptionRow::text(
            t!("row_group_name"),
            "",
            name_char,
            MAX_NAME,
            t!("row_empty"),
        )];
        self.creating_group =
            Some(OptionForm::new(t!("group_create_title"), rows).with_hint(t!("create_hint")));
    }

    pub(super) fn create_group_key(&mut self, code: KeyCode) {
        let Some(form) = self.creating_group.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.creating_group = None,
            OptionOutcome::Review => self.review_create_group(),
            OptionOutcome::Apply => self.apply_create_group(),
        }
    }

    fn review_create_group(&mut self) {
        let taken = |name: &str| self.snapshot.as_ref().is_some_and(|s| s.name_taken(name));
        let Some(form) = self.creating_group.as_ref() else {
            return;
        };
        let name = form.typed(NAME).to_owned();
        let refusal = if !valid_name(&name) {
            Some(t!("name_invalid"))
        } else if is_powerful(&name) {
            Some(t!("group_name_powerful"))
        } else if taken(&name) {
            Some(t!("name_taken"))
        } else {
            None
        };
        let key = if self.declarative {
            "group_create_question_nixos"
        } else {
            "group_create_question"
        };
        let question = t!(key, name = name);
        if let Some(form) = self.creating_group.as_mut() {
            match refusal {
                Some(why) => form.refuse(NAME, why),
                None => form.ask(question),
            }
        }
    }

    fn apply_create_group(&mut self) {
        let Some(form) = self.creating_group.take() else {
            return;
        };
        let name = form.typed(NAME).to_owned();
        if !valid_name(&name) || is_powerful(&name) {
            return;
        }
        if self.declarative {
            self.suggestion = Some(crate::nixos::group_suggestion(&name, &[]));
            self.notice = Some((t!("group_suggested", name = name).into_owned(), true));
            return;
        }
        self.send(Action::CreateGroup { name });
    }

    pub(super) fn edit_members(&mut self) {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        let Some(group) = self.current_group() else {
            self.notice = Some((t!("members_select_group").into_owned(), false));
            return;
        };
        if is_powerful(&group.name) {
            let name = group.name.clone();
            self.notice = Some((t!("group_powerful", name = name).into_owned(), false));
            return;
        }
        if !changeable(&group.name, group.gid) {
            self.notice = Some((t!("group_not_changeable").into_owned(), false));
            return;
        }
        let mut entries = Vec::new();
        let mut rows = Vec::new();
        for user in snapshot
            .users
            .iter()
            .filter(|u| (UID_MIN..=UID_MAX).contains(&u.uid))
        {
            let primary = user.gid == Some(group.gid);
            let was_member = group.members.contains(&user.name);
            if primary {
                rows.push(OptionRow::fixed(&user.name, t!("main_group_member")));
            } else {
                rows.push(OptionRow::toggle(&user.name, was_member));
            }
            entries.push(Entry {
                user: user.name.clone(),
                was_member,
                primary,
            });
        }
        if entries.is_empty() {
            let name = group.name.clone();
            self.notice = Some((t!("group_no_people", name = name).into_owned(), false));
            return;
        }
        let title = t!("members_title", name = group.name);
        let form = OptionForm::new(title, rows).with_hint(t!("members_hint"));
        self.editing_members = Some(EditingMembers {
            group: group.name.clone(),
            original_members: group.members.clone(),
            entries,
            form,
        });
    }

    pub(super) fn members_key(&mut self, code: KeyCode) {
        let Some(editing) = self.editing_members.as_mut() else {
            return;
        };
        match editing.form.handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.editing_members = None,
            OptionOutcome::Review => self.review_members(),
            OptionOutcome::Apply => self.apply_members(),
        }
    }

    fn review_members(&mut self) {
        let declarative = self.declarative;
        let Some(editing) = self.editing_members.as_mut() else {
            return;
        };
        let (add, remove) = editing.changes();
        if add.is_empty() && remove.is_empty() {
            editing.form.refuse(0, t!("members_unchanged"));
            return;
        }
        if editing.resulting_members(&add, &remove).len() > MAX_MEMBERS {
            editing.form.refuse(0, t!("members_limit"));
            return;
        }
        let key = if declarative {
            "members_question_nixos"
        } else {
            "members_question"
        };
        let question = t!(key, name = editing.group);
        editing.form.ask(question);
    }

    fn apply_members(&mut self) {
        let Some(editing) = self.editing_members.take() else {
            return;
        };
        let (add, remove) = editing.changes();
        if add.is_empty() && remove.is_empty() {
            return;
        }
        if self.declarative {
            let members = editing.resulting_members(&add, &remove);
            self.suggestion = Some(crate::nixos::group_suggestion(&editing.group, &members));
            self.notice = Some((
                t!("group_suggested", name = editing.group).into_owned(),
                true,
            ));
            return;
        }
        self.send(Action::Members {
            group: editing.group,
            add,
            remove,
        });
    }
}
