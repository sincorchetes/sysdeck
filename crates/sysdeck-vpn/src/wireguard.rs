//! The form where a WireGuard VPN is filled in by hand: the keys, the address and the peer,
//! one row each. What is typed is written as the `.conf` of `wg-quick` and read by the same
//! code that imports one (`sysdeck_core::vpn_import`), so the checks are the same and what
//! is refused is said on the row to blame, before anything leaves the panel.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::vpn_import::{self, ImportError};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use crate::{
    nm::{Config, explain},
    wgkey,
};

/// The row of the preshared key, which F3 fills.
const PRESHARED_ROW: usize = 6;

/// The row after those of the `.conf`, which only shows the public key of this end.
const PUBLIC_ROW: usize = ROWS.len();

/// Where in the `.conf` a row goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Interface,
    Peer,
}

struct Row {
    /// The key of its label in the catalogs.
    label: &'static str,
    /// What the `.conf` calls it.
    name: &'static str,
    section: Section,
    required: bool,
    /// Typed as stars.
    secret: bool,
    /// What the row starts with.
    start: &'static str,
}

const fn row(label: &'static str, name: &'static str, section: Section) -> Row {
    Row {
        label,
        name,
        section,
        required: false,
        secret: false,
        start: "",
    }
}

const ROWS: [Row; 10] = [
    Row {
        required: true,
        secret: true,
        ..row("wg_private_key", "PrivateKey", Section::Interface)
    },
    Row {
        required: true,
        ..row("wg_address", "Address", Section::Interface)
    },
    row("wg_dns", "DNS", Section::Interface),
    row("wg_listen_port", "ListenPort", Section::Interface),
    row("wg_mtu", "MTU", Section::Interface),
    Row {
        required: true,
        ..row("wg_peer_key", "PublicKey", Section::Peer)
    },
    Row {
        secret: true,
        ..row("wg_preshared_key", "PresharedKey", Section::Peer)
    },
    row("wg_endpoint", "Endpoint", Section::Peer),
    Row {
        required: true,
        start: "0.0.0.0/0, ::/0",
        ..row("wg_allowed_ips", "AllowedIPs", Section::Peer)
    },
    row("wg_keepalive", "PersistentKeepalive", Section::Peer),
];

/// Longest text of a row: a list of addresses is the longest thing a row takes.
const MAX_TEXT: usize = 256;

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancelled,
    /// The configuration to save.
    Apply(Config),
}

pub struct WireGuard {
    form: OptionForm,
}

fn lines_of(values: &[String]) -> (String, Vec<(usize, usize)>) {
    let mut text = String::new();
    let mut at = Vec::new();
    let mut line = 0;
    for section in [Section::Interface, Section::Peer] {
        text.push_str(if section == Section::Interface {
            "[Interface]\n"
        } else {
            "[Peer]\n"
        });
        line += 1;
        for (index, row) in ROWS.iter().enumerate() {
            if row.section == section && !values[index].is_empty() {
                text.push_str(&format!("{} = {}\n", row.name, values[index]));
                line += 1;
                at.push((line, index));
            }
        }
    }
    (text, at)
}

impl WireGuard {
    pub fn new(name: &str) -> Self {
        let rows = ROWS
            .iter()
            .map(|row| {
                let label = format!("{}{}", t!(row.label), if row.required { " *" } else { "" });
                if row.secret {
                    OptionRow::secret(label, MAX_TEXT, t!("field_unset"))
                } else {
                    OptionRow::text(
                        label,
                        row.start,
                        |c| !c.is_control(),
                        MAX_TEXT,
                        t!("field_unset"),
                    )
                }
            })
            .chain([OptionRow::fixed(t!("wg_own_public"), "")])
            .collect();
        Self {
            form: OptionForm::new(t!("wg_title", name = name), rows)
                .with_hint(t!("wg_hint"))
                .showing_whole_values(),
        }
    }

    /// Shows the public key of the private key that is typed, which is what the other end
    /// of the tunnel is given.
    fn show_public_key(&mut self) {
        let shown = wgkey::public_of(self.form.typed(0)).unwrap_or_default();
        self.form.set_text(PUBLIC_ROW, &shown);
    }

    /// Puts a new private key in its row, whatever was there.
    fn new_private_key(&mut self) {
        match wgkey::generate() {
            Ok(key) => {
                self.form.set_text(0, &key);
            }
            Err(_) => self.form.refuse(0, t!("wg_no_random")),
        }
    }

    /// Puts a new preshared key in its row, whatever was there. The other end of the tunnel
    /// needs the same one, so it is shown nowhere (the row is stars) and is copied from the
    /// keyring, or typed there, when the peer is set up.
    fn new_preshared_key(&mut self) {
        match wgkey::generate_preshared() {
            Ok(key) => {
                self.form.set_text(PRESHARED_ROW, &key);
            }
            Err(_) => self.form.refuse(PRESHARED_ROW, t!("wg_no_random")),
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        self.form.draw(frame, area);
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        match code {
            KeyCode::F(2) => {
                self.new_private_key();
                self.show_public_key();
                return Outcome::Open;
            }
            KeyCode::F(3) => {
                self.new_preshared_key();
                return Outcome::Open;
            }
            _ => {}
        }
        let outcome = match self.form.handle_key(code) {
            OptionOutcome::Cancelled => Outcome::Cancelled,
            OptionOutcome::Review => self.review(),
            OptionOutcome::Open | OptionOutcome::Apply => Outcome::Open,
        };
        self.show_public_key();
        outcome
    }

    fn review(&mut self) -> Outcome {
        let values: Vec<String> = (0..ROWS.len())
            .map(|at| self.form.typed(at).trim().to_owned())
            .collect();
        if let Some(missing) = ROWS
            .iter()
            .zip(&values)
            .position(|(row, value)| row.required && value.is_empty())
        {
            self.form.refuse(missing, t!("field_required"));
            return Outcome::Open;
        }
        let (text, at) = lines_of(&values);
        match vpn_import::wireguard("vpn", &text) {
            Ok(_) => Outcome::Apply(Config(text)),
            Err(error) => {
                let row = match error {
                    ImportError::Bad(line, _) => {
                        at.iter().find(|(l, _)| *l == line).map(|(_, r)| *r)
                    }
                    _ => None,
                };
                let reason = match error {
                    ImportError::Bad(..) => t!("wg_not_valid").into_owned(),
                    other => explain(&other),
                };
                self.form.refuse(row.unwrap_or(0), reason);
                Outcome::Open
            }
        }
    }
}

#[cfg(test)]
mod tests;
