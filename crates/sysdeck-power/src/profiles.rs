//! The power profiles of the user's own: a name and whatever is to be set together. The lines
//! that show them, the form that makes and edits them, and what applying one comes to.
//!
//! A profile may be made on one machine and used on another (the file can be shared), so the form
//! always offers every setting and applying one sets only what this machine takes and says what
//! it left out.

use crossterm::event::KeyCode;
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_core::{
    config::Store,
    user_profile::{SaveError, UserProfile, can_save},
};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow, palette};

use crate::{
    model::{ChargeMode, Refusal, Saving, Snapshot, SystemProfile},
    panel::{PowerPanel, Row},
    power::Command,
};

/// The form that is open, and the profile it edits (none for a new one).
pub struct ProfileForm {
    form: OptionForm,
    replacing: Option<String>,
}

const NAME: usize = 0;
const SYSTEM: usize = 1;
const USB: usize = 2;
const SATA: usize = 3;
const CHARGE: usize = 4;

fn name_char(c: char) -> bool {
    !c.is_control()
}

fn choices(first: &str, rest: &[String]) -> Vec<String> {
    std::iter::once(first.to_owned())
        .chain(rest.iter().cloned())
        .collect()
}

fn system_label(profile: SystemProfile) -> String {
    match profile {
        SystemProfile::FullPerformance => t!("sys_full_performance"),
        SystemProfile::Performance => t!("sys_performance"),
        SystemProfile::Balanced => t!("sys_balanced"),
        SystemProfile::PowerSave => t!("sys_power_save"),
    }
    .into_owned()
}

fn charge_label(mode: ChargeMode) -> String {
    match mode {
        ChargeMode::Full => t!("charge_full"),
        ChargeMode::Limit80 => t!("charge_limit_80"),
        ChargeMode::Bypass => t!("charge_bypass"),
    }
    .into_owned()
}

fn on_off(on: Option<bool>) -> usize {
    match on {
        None => 0,
        Some(true) => 1,
        Some(false) => 2,
    }
}

fn from_on_off(at: usize) -> Option<bool> {
    match at {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

fn form_for(profile: &UserProfile, title: String) -> OptionForm {
    let keep = t!("p_keep").into_owned();
    let switch = [t!("p_on").into_owned(), t!("p_off").into_owned()];
    let systems: Vec<String> = SystemProfile::ALL
        .iter()
        .map(|p| system_label(*p))
        .collect();
    let charges: Vec<String> = ChargeMode::ALL.iter().map(|m| charge_label(*m)).collect();
    let at = |found: Option<usize>| found.map_or(0, |i| i + 1);
    let rows = vec![
        OptionRow::text(
            t!("p_name"),
            profile.name.clone(),
            name_char,
            32,
            t!("p_required"),
        ),
        OptionRow::choice(
            t!("system_title"),
            choices(&keep, &systems),
            at(profile
                .system_profile()
                .and_then(|p| SystemProfile::ALL.iter().position(|a| *a == p))),
        ),
        OptionRow::choice(
            t!("saving_usb"),
            choices(&keep, &switch),
            on_off(profile.usb_autosuspend),
        ),
        OptionRow::choice(
            t!("saving_sata"),
            choices(&keep, &switch),
            on_off(profile.sata_link_power),
        ),
        OptionRow::choice(
            t!("charge_title"),
            choices(&keep, &charges),
            at(profile
                .charge_mode()
                .and_then(|m| ChargeMode::ALL.iter().position(|a| *a == m))),
        ),
    ];
    OptionForm::new(title, rows)
}

/// The profile the rows describe.
fn read(form: &OptionForm) -> UserProfile {
    let pick = |at: usize| at.checked_sub(1);
    UserProfile {
        name: form.typed(NAME).trim().to_owned(),
        system: pick(form.chosen(SYSTEM))
            .and_then(|i| SystemProfile::ALL.get(i))
            .map(|p| p.key().to_owned()),
        usb_autosuspend: from_on_off(form.chosen(USB)),
        sata_link_power: from_on_off(form.chosen(SATA)),
        charge: pick(form.chosen(CHARGE))
            .and_then(|i| ChargeMode::ALL.get(i))
            .map(|m| m.key().to_owned()),
    }
}

/// What a profile sets, in a line.
pub(crate) fn summary(profile: &UserProfile) -> String {
    let state = |on: bool| if on { t!("p_on") } else { t!("p_off") };
    let mut parts = vec![];
    if let Some(p) = profile.system_profile() {
        parts.push(system_label(p));
    }
    if let Some(on) = profile.usb_autosuspend {
        parts.push(format!("{} {}", t!("saving_usb"), state(on)));
    }
    if let Some(on) = profile.sata_link_power {
        parts.push(format!("{} {}", t!("saving_sata"), state(on)));
    }
    if let Some(m) = profile.charge_mode() {
        parts.push(charge_label(m));
    }
    parts.join(" \u{b7} ")
}

pub(crate) fn line(profile: &UserProfile, under_cursor: bool) -> Line<'static> {
    let line = Line::from(vec![
        Span::styled(
            format!(" \u{25cb} {:<18}", profile.name),
            Style::new()
                .fg(palette::text())
                .add_modifier(Modifier::empty()),
        ),
        Span::styled(summary(profile), Style::new().fg(palette::muted())),
    ]);
    if under_cursor {
        line.style(Style::new().bg(palette::surface()))
    } else {
        line
    }
}

/// What applying a profile asks, and what this machine leaves out.
pub(crate) fn steps(profile: &UserProfile, snapshot: &Snapshot) -> (Vec<Command>, Vec<String>) {
    let (mut steps, mut left_out) = (vec![], vec![]);
    let system = snapshot.system.as_ref();
    if let Some(p) = profile.system_profile() {
        let taken =
            system.is_some_and(|s| s.profiles.iter().any(|(q, why)| *q == p && why.is_none()));
        let refused = system
            .and_then(|s| s.profiles.iter().find(|(q, _)| *q == p))
            .is_some_and(|(_, why)| *why == Some(Refusal::NeedsMains));
        match (taken, refused) {
            (true, _) => steps.push(Command::ApplySystem(p)),
            (_, true) => left_out.push(t!("needs_mains_short").into_owned()),
            _ => left_out.push(system_label(p)),
        }
    }
    let offered =
        |saving: Saving| system.is_some_and(|s| s.savings.iter().any(|(v, _)| *v == saving));
    for (saving, on, name) in [
        (
            Saving::UsbAutosuspend,
            profile.usb_autosuspend,
            t!("saving_usb"),
        ),
        (
            Saving::SataLinkPower,
            profile.sata_link_power,
            t!("saving_sata"),
        ),
    ] {
        match on {
            Some(on) if offered(saving) => steps.push(Command::SetSaving { saving, on }),
            Some(_) => left_out.push(name.into_owned()),
            None => {}
        }
    }
    if let Some(mode) = profile.charge_mode() {
        let offered = system
            .and_then(|s| s.charge.as_ref())
            .is_some_and(|c| c.modes.contains(&mode));
        if offered {
            steps.push(Command::SetCharge(mode));
        } else {
            left_out.push(charge_label(mode));
        }
    }
    (steps, left_out)
}

/// The blocking part: the file of the configuration.
pub fn saved() -> Vec<UserProfile> {
    Store::of_user().map_or(vec![], |store| store.load().config.power_profiles)
}

pub fn save(replacing: Option<String>, profile: UserProfile) -> Result<(), String> {
    let store = Store::of_user().ok_or_else(|| "no configuration folder".to_owned())?;
    let mut refused = None;
    store
        .update(|config| {
            refused = config
                .save_power_profile(replacing.as_deref(), profile)
                .err();
        })
        .map_err(|e| e.to_string())?;
    refused.map_or(Ok(()), |why| Err(save_error(why)))
}

fn save_error(error: SaveError) -> String {
    match error {
        SaveError::Invalid(why) => why.to_string(),
        SaveError::Taken => "another profile has that name".to_owned(),
        SaveError::Full => "there are already as many profiles as can be kept".to_owned(),
    }
}

pub fn delete(name: String) -> Result<(), String> {
    let store = Store::of_user().ok_or_else(|| "no configuration folder".to_owned())?;
    store
        .update(|config| config.delete_power_profile(&name))
        .map_err(|e| e.to_string())
}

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

/// The row a mistake is in, and what to say there.
fn blame(error: SaveError) -> (usize, String) {
    use sysdeck_core::user_profile::ProfileError;
    match error {
        SaveError::Invalid(ProfileError::Name) => (NAME, t!("p_err_name").into_owned()),
        SaveError::Invalid(ProfileError::Empty) => (SYSTEM, t!("p_err_empty").into_owned()),
        SaveError::Taken => (NAME, t!("p_err_taken").into_owned()),
        SaveError::Full => (NAME, t!("p_err_full").into_owned()),
    }
}

impl ProfileForm {
    pub(crate) fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        self.form.draw(frame, area);
    }
}

#[cfg(test)]
mod tests;
