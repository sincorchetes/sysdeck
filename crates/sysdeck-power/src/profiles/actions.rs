//! What the panel does with the profiles of the user's: make, edit, delete and apply them.

use super::*;

impl PowerPanel {
    /// The profile of the user's under the cursor, if the cursor is on one.
    fn mine_under_cursor(&self) -> Option<UserProfile> {
        match self.rows().get(self.cursor())? {
            Row::Mine(name) => self.mine.iter().find(|p| &p.name == name).cloned(),
            _ => None,
        }
    }

    /// `n`: a form for a new profile.
    pub(crate) fn new_profile(&mut self) {
        let form = form_for(
            &UserProfile::default(),
            t!("new_profile_title").into_owned(),
        );
        self.form = Some(ProfileForm {
            form,
            replacing: None,
        });
    }

    /// `e`: the same form, with the profile under the cursor.
    pub(crate) fn edit_profile(&mut self) {
        if let Some(profile) = self.mine_under_cursor() {
            let form = form_for(&profile, t!("edit_profile_title").into_owned());
            self.form = Some(ProfileForm {
                form,
                replacing: Some(profile.name),
            });
        }
    }

    /// `x`: asks, and the next key says.
    pub(crate) fn delete_profile(&mut self) {
        self.asking = self.mine_under_cursor().map(|p| p.name);
    }

    /// The answer to the question of `x`.
    pub(crate) fn answer(&mut self, code: KeyCode) {
        if let (Some(name), KeyCode::Char('y')) = (self.asking.take(), code) {
            self.send(Command::DeleteProfile(name));
        }
    }

    /// Enter on a profile of the user's: sets what this machine takes, in order.
    pub(crate) fn apply_profile(&mut self, name: &str) {
        let Some(profile) = self.mine.iter().find(|p| p.name == name).cloned() else {
            return;
        };
        let Some(snapshot) = self.snapshot() else {
            return;
        };
        let (steps, left_out) = steps(&profile, snapshot);
        if steps.is_empty() {
            self.notice = Some(t!("p_nothing_here").into_owned());
            return;
        }
        self.send(Command::Sequence(steps));
        if !left_out.is_empty() {
            self.notice = Some(t!("p_left_out", what = left_out.join(", ")).into_owned());
        }
    }

    /// A key while the form is open.
    pub(crate) fn type_in_form(&mut self, code: KeyCode) {
        let Some(open) = self.form.as_mut() else {
            return;
        };
        match open.form.handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.form = None,
            OptionOutcome::Review => self.review_profile(),
            OptionOutcome::Apply => self.save_profile(),
        }
    }

    fn review_profile(&mut self) {
        let Some(open) = self.form.as_mut() else {
            return;
        };
        let profile = read(&open.form);
        match can_save(&self.mine, open.replacing.as_deref(), &profile) {
            Ok(()) => open.form.ask(t!("p_question", name = profile.name.clone())),
            Err(error) => {
                let (row, text) = blame(error);
                open.form.refuse(row, text);
            }
        }
    }

    fn save_profile(&mut self) {
        if let Some(open) = self.form.take() {
            let profile = read(&open.form);
            self.send(Command::SaveProfile {
                replacing: open.replacing,
                profile,
            });
        }
    }
}
