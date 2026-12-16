//! What the `a` key does: lists the plugins NetworkManager has, asks which one and what to
//! call the VPN, saves it empty, and opens its options for the user to fill in. WireGuard has
//! no plugin: choosing it leads to the import of its file.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::vpn_plugins::{MAX_NAME, Plugin};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::VpnPanel;
use crate::{
    nm::{Command, Report},
    wireguard::{Outcome as WgOutcome, WireGuard},
};

const PLUGIN_ROW: usize = 0;
const NAME_ROW: usize = 1;

/// The form where a VPN is added, and the plugins its first row chooses among.
#[derive(Default)]
pub(super) struct Adding {
    /// The plugins were asked for and have not come yet.
    waiting: bool,
    plugins: Vec<Plugin>,
    /// The plugin of the VPN that was asked to be saved, until it is.
    pub(super) creating: Option<String>,
    pub(super) form: Option<OptionForm>,
    /// The rows of a WireGuard VPN, and the name it will have.
    wireguard: Option<(String, WireGuard)>,
}

impl Adding {
    pub(super) fn is_open(&self) -> bool {
        self.form.is_some() || self.wireguard.is_some()
    }

    pub(super) fn draw(&self, frame: &mut Frame, area: Rect) {
        if let Some(form) = &self.form {
            form.draw(frame, area);
        }
        if let Some((_, form)) = &self.wireguard {
            form.draw(frame, area);
        }
    }
}

fn is_text(c: char) -> bool {
    !c.is_control()
}

impl VpnPanel {
    /// Asks which plugins are installed; the form opens when the answer comes.
    pub(super) fn ask_to_add(&mut self) {
        if self.adding.waiting {
            return;
        }
        self.adding.waiting = self.send(Command::LoadPlugins);
    }

    pub(super) fn stop_waiting_for_plugins(&mut self) {
        self.adding.waiting = false;
    }

    pub(super) fn plugins_loaded(&mut self, plugins: Vec<Plugin>) {
        self.pending = self.pending.saturating_sub(1);
        if !std::mem::take(&mut self.adding.waiting) {
            return;
        }
        let mut names: Vec<String> = plugins.iter().map(|p| p.name.clone()).collect();
        names.push(t!("add_wireguard").into_owned());
        names.push(t!("add_wireguard_fill").into_owned());
        self.adding.plugins = plugins;
        self.adding.form = Some(OptionForm::new(
            t!("add_title"),
            vec![
                OptionRow::choice(t!("add_plugin"), names, 0),
                OptionRow::text(t!("add_name"), "", is_text, MAX_NAME, t!("add_name_empty")),
            ],
        ));
    }

    pub(super) fn answer_add(&mut self, code: KeyCode) {
        if self.adding.wireguard.is_some() {
            self.answer_wireguard(code);
            return;
        }
        let Some(form) = self.adding.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            OptionOutcome::Open | OptionOutcome::Apply => {}
            OptionOutcome::Cancelled => self.adding.form = None,
            OptionOutcome::Review => self.review_add(),
        }
    }

    /// Why this name cannot be given to a new VPN, if it cannot.
    fn name_refusal(&self, name: &str) -> Option<String> {
        if name.is_empty() {
            Some(t!("add_name_missing").into_owned())
        } else if self.vpns().iter().any(|vpn| vpn.name == name) {
            Some(t!("import_exists", name = name).into_owned())
        } else {
            None
        }
    }

    /// The last choices are WireGuard: its file is imported, or its rows are filled in.
    fn add_wireguard(&mut self, importing: bool, name: String) {
        if importing {
            self.adding.form = None;
            self.ask_for_file();
            return;
        }
        match (self.name_refusal(&name), self.adding.form.as_mut()) {
            (Some(reason), Some(form)) => form.refuse(NAME_ROW, reason),
            _ => {
                self.adding.form = None;
                self.adding.wireguard = Some((name.clone(), WireGuard::new(&name)));
            }
        }
    }

    fn answer_wireguard(&mut self, code: KeyCode) {
        let Some((name, form)) = self.adding.wireguard.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            WgOutcome::Open => {}
            WgOutcome::Cancelled => self.adding.wireguard = None,
            WgOutcome::Apply(config) => {
                let name = std::mem::take(name);
                self.adding.wireguard = None;
                self.send(Command::CreateWireGuard { name, config });
            }
        }
    }

    fn review_add(&mut self) {
        let Some(form) = &self.adding.form else {
            return;
        };
        let name = form.typed(NAME_ROW).trim().to_owned();
        let choice = form.chosen(PLUGIN_ROW);
        let Some(plugin) = self.adding.plugins.get(choice) else {
            self.add_wireguard(choice == self.adding.plugins.len(), name);
            return;
        };
        let (service, plugin_name) = (plugin.service.clone(), plugin.name.clone());
        let refusal = self.name_refusal(&name);
        match (refusal, self.adding.form.as_mut()) {
            (Some(reason), Some(form)) => form.refuse(NAME_ROW, reason),
            _ => {
                self.adding.form = None;
                if self.send(Command::Create { service, name }) {
                    self.adding.creating = Some(plugin_name);
                }
            }
        }
    }

    /// The VPN was saved: the cursor goes to it and its options open, empty as they are.
    pub(super) fn created(&mut self, result: Result<Report, String>) {
        self.pending = self.pending.saturating_sub(1);
        let plugin = self.adding.creating.take();
        match result {
            Ok(report) => {
                self.info = Some(t!("added", name = report.name).into_owned());
                self.selected = Some(report.profile.clone());
                self.open_options(report.profile, report.name, plugin, false);
            }
            Err(reason) => self.notice = Some(reason),
        }
    }
}
