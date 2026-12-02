//! The email way of the dialog: the message is written in a form, and the portal opens the
//! mail client with it.

use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::{Dialog, FilesPanel, Stage, trouble_text};
use crate::{
    job::Command,
    send::{MAX_BODY, MAX_SUBJECT, Mail, Trouble, parse_addresses},
};

/// The longest list of addresses that can be typed.
const MAX_TYPED_ADDRESSES: usize = 1024;

impl FilesPanel {
    /// Opens the form for the message: to whom (and copies), about what, and a few words.
    /// The files are named in its title, since they are not something to type.
    pub(super) fn write_mail(&mut self) {
        let Some(dialog) = self.send.as_mut() else {
            return;
        };
        let attached = match dialog.names.as_slice() {
            [name] => name.clone(),
            names => t!("mail_attached_many", count = names.len()).into_owned(),
        };
        let printable = |c: char| !c.is_control();
        let who = |label: String, empty: String| {
            OptionRow::text(label, "", printable, MAX_TYPED_ADDRESSES, empty)
        };
        let rows = vec![
            who(t!("mail_to").into_owned(), t!("mail_to_empty").into_owned()),
            who(t!("mail_cc").into_owned(), String::new()),
            who(t!("mail_bcc").into_owned(), String::new()),
            OptionRow::text(t!("mail_subject"), "", printable, MAX_SUBJECT, ""),
            OptionRow::text(t!("mail_body"), "", printable, MAX_BODY, ""),
        ];
        let title = t!("mail_title", files = attached).into_owned();
        let form = OptionForm::new(title, rows).with_hint(t!("mail_hint"));
        dialog.stage = Stage::Mail(form);
    }

    /// What a key did to the message form.
    pub(super) fn mail_outcome(&mut self, outcome: OptionOutcome) {
        match outcome {
            OptionOutcome::Cancelled => self.send = None,
            OptionOutcome::Review => self.compose(),
            OptionOutcome::Open | OptionOutcome::Apply => {}
        }
    }

    /// The message is checked, and the mail client asked for.
    fn compose(&mut self) {
        let Some(dialog) = self.send.as_mut() else {
            return;
        };
        let Stage::Mail(form) = &mut dialog.stage else {
            return;
        };
        let mut lists = Vec::new();
        for row in 0..3 {
            let Some(list) = parse_addresses(form.typed(row)) else {
                form.refuse(row, t!("mail_bad_address"));
                return;
            };
            lists.push(list);
        }
        let mut lists = lists.into_iter();
        let mail = Mail {
            to: lists.next().unwrap_or_default(),
            cc: lists.next().unwrap_or_default(),
            bcc: lists.next().unwrap_or_default(),
            subject: form.typed(3).to_owned(),
            body: form.typed(4).to_owned(),
        };
        let files = dialog.files.clone();
        dialog.stage = Stage::Composing;
        if !self.send(Command::Email { mail, files }) {
            self.send = None;
        }
    }

    /// The portal answered: the mail client is open, or it is not and the line below says why.
    pub(in crate::panel) fn emailed(&mut self, result: Result<(), Trouble>) {
        let was_composing = matches!(
            self.send,
            Some(Dialog {
                stage: Stage::Composing,
                ..
            })
        );
        if !was_composing {
            return;
        }
        self.send = None;
        match result {
            Ok(()) => self.work.info = Some(t!("mail_opened").into_owned()),
            Err(trouble) => self.notice = Some(trouble_text(&trouble)),
        }
    }
}
