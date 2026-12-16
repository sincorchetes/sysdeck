//! What the `g` key does (`Ctrl+G` in the launcher): asks on which graphics card the program
//! under the cursor should be started, and whether to remember it for that application. The
//! environment that points the program to the card is made by the backend, which looks the
//! card up again when it starts the program.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::{
    favorite_app::format_terminal_command,
    gpu_select::{self, Choice},
};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::{AppsPanel, Modal, PendingConfirm, actions::Launchable};
use crate::{backend::Action, job::Request};

const CARD_ROW: usize = 0;
const REMEMBER_ROW: usize = 1;

/// The question on screen: the program to start and the cards to choose among.
pub(crate) struct Pick {
    app: Launchable,
    cards: Vec<Choice>,
    pub(crate) form: OptionForm,
}

/// How a card is named in the list: who made it, its driver, where it is, and which one the
/// machine started with.
fn label(card: &Choice) -> String {
    let main = if card.primary {
        t!("gpu_main").into_owned()
    } else {
        String::new()
    };
    format!("{} {} {}{main}", card.vendor, card.driver_name, card.pci)
}

impl AppsPanel {
    /// The card saved for the application, if it is still one that can be chosen. One that
    /// is not (taken away, given to a virtual machine) is not an error: the program starts on
    /// the usual card.
    pub(super) fn saved_gpu(&self, key: &str) -> Option<String> {
        let pci = self.snapshot.as_ref()?.app_gpu.get(key)?;
        gpu_select::detect(&self.sys_root)
            .iter()
            .any(|card| card.pci == pci)
            .then(|| pci.to_owned())
    }

    /// Whether a card was remembered for the application, whether or not it is still there.
    pub(super) fn has_saved_gpu(&self, key: &str) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|s| s.app_gpu.get(key).is_some())
    }

    /// Starts the program, on the card if there is one chosen. A program that needs a terminal
    /// is not started by us: its command is asked for, with the variables of the card in
    /// front of it, to be written in a tab of the Terminal.
    pub(super) fn start(
        &mut self,
        name: String,
        program: String,
        args: Vec<String>,
        terminal: bool,
        gpu: Option<String>,
    ) {
        if !terminal {
            self.send(Request::Act(Action::LaunchTransient {
                name,
                program,
                args,
                gpu,
            }));
            return;
        }
        match format_terminal_command(&program, &args) {
            Ok(cmd) => {
                let cmd = format!("{}{cmd}", self.terminal_prefix(gpu.as_deref()));
                let q = t!("ask_terminal_launch", cmd = cmd).into_owned();
                self.open_yes_no(name, q, PendingConfirm::TerminalCommand(cmd));
            }
            Err(_) => self.notice = Some((t!("err_program").into_owned(), false)),
        }
    }

    /// What goes in front of a command so that it uses the card: nothing if the card is gone
    /// or its variables are not safe to write unquoted.
    fn terminal_prefix(&self, gpu: Option<&str>) -> String {
        gpu.and_then(|pci| gpu_select::environment_for(&self.sys_root, &self.egl_dirs, pci))
            .and_then(|vars| gpu_select::shell_prefix(&vars))
            .unwrap_or_default()
    }

    /// Opens the list of cards for the program under the cursor, if there is a choice to make.
    pub(super) fn ask_gpu(&mut self) {
        let Some(app) = self.launchable() else {
            return;
        };
        let cards = gpu_select::detect(&self.sys_root);
        if cards.len() < 2 {
            self.notice = Some((t!("gpu_one_card").into_owned(), false));
            return;
        }
        let saved = self.saved_gpu(&app.key);
        let at = cards
            .iter()
            .position(|c| Some(&c.pci) == saved.as_ref())
            .map_or(0, |i| i + 1);
        let mut labels = vec![t!("gpu_default").into_owned()];
        labels.extend(cards.iter().map(label));
        let rows = vec![
            OptionRow::choice(t!("gpu_card"), labels, at),
            OptionRow::toggle(t!("gpu_remember"), false),
        ];
        let form = OptionForm::new(t!("gpu_title", name = app.name), rows)
            .with_hint(t!("gpu_hint"))
            .showing_whole_values();
        self.modal = Some(Modal::Gpu(Pick { app, cards, form }));
    }

    pub(super) fn gpu_key(&mut self, mut pick: Pick, code: KeyCode) {
        match pick.form.handle_key(code) {
            OptionOutcome::Cancelled => {}
            OptionOutcome::Review => {
                let chosen = pick.form.chosen(CARD_ROW).checked_sub(1);
                let gpu = chosen
                    .and_then(|i| pick.cards.get(i))
                    .map(|c| c.pci.clone());
                let app = pick.app;
                if pick.form.toggled(REMEMBER_ROW) {
                    self.send(Request::Act(Action::SetGpu {
                        key: app.key,
                        gpu: gpu.clone(),
                    }));
                }
                self.start(app.name, app.program, app.args, app.terminal, gpu);
            }
            OptionOutcome::Open | OptionOutcome::Apply => self.modal = Some(Modal::Gpu(pick)),
        }
    }
}
