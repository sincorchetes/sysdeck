//! What the `g` key does: asks on which graphics card the program under the cursor should
//! be started. The environment that points the program to the card is made by the backend,
//! which looks the card up again when it starts the program.

use rust_i18n::t;
use sysdeck_core::gpu_select::{self, Choice};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::{AppsPanel, Modal};
use crate::{backend::Action, job::Request};

/// The question on screen: the program to start and the cards to choose among.
pub(crate) struct Pick {
    name: String,
    program: String,
    args: Vec<String>,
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
    /// Opens the list of cards for the program under the cursor, if there is a choice to make.
    pub(super) fn ask_gpu(&mut self) {
        let Some((name, program, args, terminal)) = self.launchable() else {
            return;
        };
        if terminal {
            self.notice = Some((t!("gpu_not_terminal").into_owned(), false));
            return;
        }
        let cards = gpu_select::detect(&self.sys_root);
        if cards.len() < 2 {
            self.notice = Some((t!("gpu_one_card").into_owned(), false));
            return;
        }
        let labels = cards.iter().map(label).collect();
        let rows = vec![OptionRow::choice(t!("gpu_card"), labels, 0)];
        let form = OptionForm::new(t!("gpu_title", name = name), rows)
            .with_hint(t!("gpu_hint"))
            .showing_whole_values();
        self.modal = Some(Modal::Gpu(Pick {
            name,
            program,
            args,
            cards,
            form,
        }));
    }

    pub(super) fn gpu_key(&mut self, mut pick: Pick, code: crossterm::event::KeyCode) {
        match pick.form.handle_key(code) {
            OptionOutcome::Cancelled => {}
            OptionOutcome::Review => {
                let gpu = pick.cards.get(pick.form.chosen(0)).map(|c| c.pci.clone());
                self.send(Request::Act(Action::LaunchTransient {
                    name: pick.name,
                    program: pick.program,
                    args: pick.args,
                    gpu,
                }));
            }
            OptionOutcome::Open | OptionOutcome::Apply => self.modal = Some(Modal::Gpu(pick)),
        }
    }
}
