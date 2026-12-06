//! Sending files to another device or by email: choose the way, then the device or the
//! message, and watch it go. The dialog takes every key while it is open.

use std::path::PathBuf;

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{Load, OptionForm};

use super::FilesPanel;
use crate::{
    job::Command,
    model::Kind,
    send::{Cancel, MAX_FILES, Peer, Step, Trouble},
};

/// The ways to send there are: Bluetooth and email.
pub(crate) const WAYS: usize = 2;

mod mail;

/// What the dialog is doing.
pub(crate) enum Stage {
    /// Choosing the way, the cursor on one.
    Way(usize),
    /// Choosing the device, once the list has come.
    Devices {
        list: Load<Vec<Peer>, Trouble>,
        cursor: usize,
    },
    /// The files are going; `step` is how far, once it is known.
    Sending {
        peer: Peer,
        step: Option<Step>,
        cancel: Cancel,
    },
    /// Writing the message the mail client will open with.
    Mail(OptionForm),
    /// The portal is opening the mail client.
    Composing,
}

pub(crate) struct Dialog {
    /// The names of what is sent, to be shown.
    pub(crate) names: Vec<String>,
    files: Vec<PathBuf>,
    pub(crate) stage: Stage,
}

impl FilesPanel {
    /// Opens the dialog for the marked files, or the one under the cursor.
    pub(super) fn ask_send(&mut self) {
        match self.files_to_send() {
            Ok((names, files)) => {
                self.send = Some(Dialog {
                    names,
                    files,
                    stage: Stage::Way(0),
                });
            }
            Err(reason) => self.notice = Some(t!(reason).into_owned()),
        }
    }

    /// What can be sent: regular files only (not folders, links or what is neither).
    fn files_to_send(&self) -> Result<(Vec<String>, Vec<PathBuf>), &'static str> {
        let names = self.chosen()?;
        if names.len() > MAX_FILES {
            return Err("too_many_to_send");
        }
        let listing = self.listing().ok_or("nothing_here")?;
        let all_files = names.iter().all(|name| {
            listing
                .entries
                .iter()
                .any(|e| &e.name == name && e.kind == Kind::File)
        });
        if !all_files {
            return Err("only_files");
        }
        let files = names.iter().map(|name| self.folder.join(name)).collect();
        Ok((names, files))
    }

    /// A key while the dialog is open.
    pub(super) fn send_key(&mut self, code: KeyCode) {
        let Some(dialog) = self.send.as_mut() else {
            return;
        };
        let leaving = matches!(code, KeyCode::Esc | KeyCode::Char('q'));
        match &mut dialog.stage {
            Stage::Mail(form) => {
                let outcome = form.handle_key(code);
                self.mail_outcome(outcome);
            }
            Stage::Sending { cancel, .. } => {
                if leaving {
                    cancel.cancel();
                }
            }
            Stage::Composing => {}
            _ if leaving => self.send = None,
            Stage::Way(cursor) => match code {
                KeyCode::Down | KeyCode::Char('j') => *cursor = (*cursor + 1).min(WAYS - 1),
                KeyCode::Up | KeyCode::Char('k') => *cursor = cursor.saturating_sub(1),
                KeyCode::Enter if *cursor == 0 => self.look_for_devices(),
                KeyCode::Enter => self.write_mail(),
                _ => {}
            },
            Stage::Devices { list, cursor } => {
                let count = match list {
                    Load::Ready(peers) => peers.len(),
                    _ => 0,
                };
                match code {
                    KeyCode::Down | KeyCode::Char('j') => {
                        *cursor = (*cursor + 1).min(count.saturating_sub(1));
                    }
                    KeyCode::Up | KeyCode::Char('k') => *cursor = cursor.saturating_sub(1),
                    KeyCode::Enter => self.start_sending(),
                    _ => {}
                }
            }
        }
    }

    fn look_for_devices(&mut self) {
        if let Some(dialog) = self.send.as_mut() {
            dialog.stage = Stage::Devices {
                list: Load::Loading,
                cursor: 0,
            };
        }
        if !self.send(Command::Devices) {
            self.send = None;
        }
    }

    fn start_sending(&mut self) {
        let Some(dialog) = self.send.as_mut() else {
            return;
        };
        let Stage::Devices {
            list: Load::Ready(peers),
            cursor,
        } = &dialog.stage
        else {
            return;
        };
        let Some(peer) = peers.get(*cursor).cloned() else {
            return;
        };
        let (files, cancel) = (dialog.files.clone(), Cancel::default());
        dialog.stage = Stage::Sending {
            peer: peer.clone(),
            step: None,
            cancel: cancel.clone(),
        };
        if !self.send(Command::Send {
            peer,
            files,
            cancel,
        }) {
            self.send = None;
        }
    }

    /// The devices came: shown if the dialog is still waiting for them.
    pub(super) fn devices_came(&mut self, result: Result<Vec<Peer>, Trouble>) {
        let Some(Dialog {
            stage: stage @ Stage::Devices { .. },
            ..
        }) = self.send.as_mut()
        else {
            return;
        };
        let list = match result {
            Ok(peers) => Load::Ready(peers),
            Err(trouble) => Load::Failed(trouble),
        };
        *stage = Stage::Devices { list, cursor: 0 };
    }

    pub(super) fn progress(&mut self, now: Step) {
        if let Some(Dialog {
            stage: Stage::Sending { step, .. },
            ..
        }) = self.send.as_mut()
        {
            *step = Some(now);
        }
    }

    /// The sending is over: the dialog closes and the line below says how it went.
    pub(super) fn sent(&mut self, result: Result<usize, Trouble>) {
        let peer = match self.send.take() {
            Some(Dialog {
                stage: Stage::Sending { peer, .. },
                ..
            }) => Some(peer),
            _ => None,
        };
        match (result, peer) {
            (Ok(count), Some(peer)) => {
                self.work.info =
                    Some(t!("send_done", count = count, name = peer.name).into_owned());
            }
            (Ok(_), None) => {}
            (Err(trouble), _) => self.notice = Some(trouble_text(&trouble)),
        }
    }
}

/// What a trouble says to the user.
pub(crate) fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoBluetooth => t!("send_no_bluetooth").into_owned(),
        Trouble::NoObex => t!("send_no_obex").into_owned(),
        Trouble::NoPortal => t!("send_no_portal").into_owned(),
        Trouble::NoMailClient => t!("send_no_mail_client").into_owned(),
        Trouble::NoApplication => t!("send_no_application").into_owned(),
        Trouble::Cancelled => t!("send_cancelled").into_owned(),
        Trouble::Refused => t!("send_refused").into_owned(),
        Trouble::NoAnswer => t!("send_no_answer").into_owned(),
        Trouble::Stalled => t!("send_stalled").into_owned(),
        Trouble::Other(error) => t!("send_failed", error = error).into_owned(),
    }
}
