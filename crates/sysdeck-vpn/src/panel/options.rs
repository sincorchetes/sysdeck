//! What the `o` key does: asks for the options of the VPN's plugin, opens the form with
//! them, and sends them back when the user confirms. A plugin with rows (see `schema`) gets
//! them labelled; `O`, and every other plugin, gets the plain list of `name = value`.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::vpn_options::Options;

use super::{Target, VpnPanel};
use crate::{
    guided::Guided,
    model::{Kind, VpnState},
    nm::Command,
    options::{OptionsForm, Outcome},
    options_draw,
};

/// The options being edited: the VPN they were asked for, and then the form.
#[derive(Default)]
pub(super) struct Editing {
    target: Option<Target>,
    pub(super) form: Option<OptionsForm>,
    pub(super) guided: Option<Guided>,
}

impl Editing {
    pub(super) fn is_open(&self) -> bool {
        self.form.is_some() || self.guided.is_some()
    }

    pub(super) fn draw(&self, frame: &mut Frame, area: Rect) {
        if let Some(form) = &self.form {
            options_draw::draw(form, frame, area);
        }
        if let Some(guided) = &self.guided {
            guided.draw(frame, area);
        }
    }
}

/// The name of the plugin a kind of VPN runs on, if it is one.
fn plugin_of(kind: &Kind) -> Option<String> {
    match kind {
        Kind::OpenVpn => Some("openvpn".to_owned()),
        Kind::Other(name) => Some(name.clone()),
        Kind::WireGuard => None,
    }
}

impl VpnPanel {
    /// Asks for the options of the plugin of the VPN under the cursor; `plain` asks for the
    /// list of `name = value` even when the plugin has rows.
    pub(super) fn edit_options(&mut self, plain: bool) {
        let Some(vpn) = self.current() else {
            return;
        };
        if self.options.target.is_some() {
            return;
        }
        if vpn.kind == Kind::WireGuard {
            self.notice = Some(t!("options_not_plugin").into_owned());
            return;
        }
        let reapply = matches!(vpn.state, VpnState::Connected | VpnState::Connecting);
        let plugin = if plain { None } else { plugin_of(&vpn.kind) };
        self.open_options(vpn.profile.clone(), vpn.name.clone(), plugin, reapply);
    }

    /// Asks for the options of this profile; the form opens when they come.
    pub(super) fn open_options(
        &mut self,
        profile: String,
        name: String,
        plugin: Option<String>,
        reapply: bool,
    ) {
        let asked = self.send(Command::LoadOptions {
            profile: profile.clone(),
        });
        if asked {
            self.options.target = Some(Target {
                profile,
                name,
                plugin,
                reapply,
            });
        }
    }

    /// The options arrived: the form opens with them.
    pub(super) fn options_loaded(&mut self, result: Result<Options, String>) {
        self.pending = self.pending.saturating_sub(1);
        match (result, &self.options.target) {
            (Ok(options), Some(target)) => {
                let guided = target
                    .plugin
                    .as_deref()
                    .and_then(|plugin| Guided::new(&target.name, plugin, &options));
                if guided.is_some() {
                    self.options.guided = guided;
                } else {
                    self.options.form = Some(OptionsForm::new(target.name.clone(), options));
                }
            }
            (Err(reason), _) => {
                self.options.target = None;
                self.notice = Some(reason);
            }
            (Ok(_), None) => {}
        }
    }

    pub(super) fn answer_options(&mut self, code: KeyCode) {
        let outcome = match (self.options.guided.as_mut(), self.options.form.as_mut()) {
            (Some(guided), _) => guided.handle_key(code),
            (None, Some(form)) => form.handle_key(code),
            (None, None) => return,
        };
        match outcome {
            Outcome::Open => {}
            Outcome::Cancelled => {
                self.close_options();
            }
            Outcome::Apply(options) => {
                if let Some(target) = self.close_options() {
                    self.send(Command::SaveOptions {
                        profile: target.profile,
                        options,
                        reapply: target.reapply,
                    });
                }
            }
        }
    }

    /// Closes the form, giving back what it was editing.
    fn close_options(&mut self) -> Option<Target> {
        self.options.form = None;
        self.options.guided = None;
        self.options.target.take()
    }
}
