//! What the `a` key does: lists the plugins NetworkManager has, asks which one and what to
//! call the VPN, saves it empty, and opens its options for the user to fill in. WireGuard has
//! no plugin: choosing it leads to the import of its file.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::vpn_plugins::{MAX_NAME, Plugin};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::VpnPanel;
use crate::nm::{Command, Report};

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
        let Some(form) = self.adding.form.as_mut() else {
            return;
        };
        match form.handle_key(code) {
            OptionOutcome::Open | OptionOutcome::Apply => {}
            OptionOutcome::Cancelled => self.adding.form = None,
            OptionOutcome::Review => self.review_add(),
        }
    }

    fn review_add(&mut self) {
        let Some(form) = &self.adding.form else {
            return;
        };
        let name = form.typed(NAME_ROW).trim().to_owned();
        let Some(plugin) = self.adding.plugins.get(form.chosen(PLUGIN_ROW)) else {
            // The last choice is WireGuard, which is imported.
            self.adding.form = None;
            self.ask_for_file();
            return;
        };
        let (service, plugin_name) = (plugin.service.clone(), plugin.name.clone());
        let refusal = if name.is_empty() {
            Some(t!("add_name_missing").into_owned())
        } else if self.vpns().iter().any(|vpn| vpn.name == name) {
            Some(t!("import_exists", name = name).into_owned())
        } else {
            None
        };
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
