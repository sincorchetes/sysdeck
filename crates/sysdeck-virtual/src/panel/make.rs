//! What the keys that make bridges and VLANs do: the form, its checks and the command.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::VirtualPanel;
use crate::{
    make::{self, MAX_NAME, Refusal},
    model::{Base, Member, Secret},
    nm::{Command, create_refusal},
};

/// The form that is open and what its rows stand for.
pub(crate) enum Maker {
    /// A bridge: rows are the name, spanning tree and one switch per `wired` interface.
    Bridge {
        form: OptionForm,
        wired: Vec<Member>,
    },
    /// A VLAN: rows are the interface it is on (one of `parents`), its id and its name.
    Vlan {
        form: OptionForm,
        parents: Vec<Member>,
    },
    /// A tunnel: rows are its kind, name, the two addresses, the id of a VXLAN and the
    /// interface it goes over (none, or one of `parents`).
    Tunnel {
        form: OptionForm,
        parents: Vec<Member>,
    },
    /// A PPPoE connection: rows are its name, the interface it goes over (one of `wired`), the
    /// user, the password and the service.
    Pppoe {
        form: OptionForm,
        wired: Vec<Member>,
    },
}

const NAME: usize = 0;
const STP: usize = 1;
const FIRST_MEMBER: usize = 2;
const PARENT: usize = 0;
const ID: usize = 1;
const VLAN_NAME: usize = 2;
const PPPOE_NAME: usize = 0;
const PPPOE_ON: usize = 1;
const USER: usize = 2;
const PASSWORD: usize = 3;
const SERVICE: usize = 4;
/// Longest id typed: 4094 has four digits.
const MAX_ID_DIGITS: usize = 4;

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// Anything printable: a connection's name, a user, a service.
fn label_char(c: char) -> bool {
    !c.is_control()
}

fn digit(c: char) -> bool {
    c.is_ascii_digit()
}

impl Maker {
    pub(crate) fn form(&self) -> &OptionForm {
        match self {
            Self::Bridge { form, .. }
            | Self::Vlan { form, .. }
            | Self::Pppoe { form, .. }
            | Self::Tunnel { form, .. } => form,
        }
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        match self {
            Self::Bridge { form, .. }
            | Self::Vlan { form, .. }
            | Self::Pppoe { form, .. }
            | Self::Tunnel { form, .. } => form,
        }
    }

    /// What the rows ask for, or the row to blame and why not. `taken` are names in use.
    fn command(&self, taken: &[String]) -> Result<Command, (usize, String)> {
        match self {
            Self::Bridge { form, wired } => {
                let name = form.typed(NAME).to_owned();
                let members: Vec<Member> = wired
                    .iter()
                    .enumerate()
                    .filter(|(at, _)| form.toggled(FIRST_MEMBER + at))
                    .map(|(_, member)| member.clone())
                    .collect();
                make::check_bridge(&name, members.len(), taken)
                    .map_err(|r| (blame_bridge(r), create_refusal(r)))?;
                Ok(Command::CreateBridge {
                    name,
                    stp: form.toggled(STP),
                    members,
                })
            }
            Self::Tunnel { form, parents } => super::tunnel::command(form, parents, taken),
            Self::Pppoe { form, wired } => {
                let parent = wired
                    .get(form.chosen(PPPOE_ON))
                    .cloned()
                    .ok_or((PPPOE_ON, t!("no_free_interfaces").into_owned()))?;
                let (name, user) = (form.typed(PPPOE_NAME), form.typed(USER));
                let (password, service) = (form.typed(PASSWORD), form.typed(SERVICE));
                make::check_pppoe(name, user, password, service, taken).map_err(|r| {
                    let row = match r {
                        Refusal::NoUser => USER,
                        Refusal::BadText => PASSWORD,
                        _ => PPPOE_NAME,
                    };
                    (row, create_refusal(r))
                })?;
                Ok(Command::CreatePppoe {
                    name: name.to_owned(),
                    parent,
                    user: user.to_owned(),
                    password: Some(password).filter(|p| !p.is_empty()).map(Secret::new),
                    service: service.to_owned(),
                })
            }
            Self::Vlan { form, parents } => {
                let parent = parents
                    .get(form.chosen(PARENT))
                    .cloned()
                    .ok_or((PARENT, t!("no_parents").into_owned()))?;
                let id: u32 = form.typed(ID).parse().unwrap_or(0);
                let typed = form.typed(VLAN_NAME);
                let name = if typed.is_empty() {
                    make::default_vlan_name(&parent.name, id)
                } else {
                    typed.to_owned()
                };
                make::check_vlan(&name, id, taken).map_err(|r| {
                    let row = if r == Refusal::BadId { ID } else { VLAN_NAME };
                    (row, create_refusal(r))
                })?;
                Ok(Command::CreateVlan { name, parent, id })
            }
        }
    }

    /// The question asked before making it.
    fn question(command: &Command) -> String {
        match command {
            Command::CreateBridge { name, .. } => t!("make_confirm_bridge", name = name),
            Command::CreateVlan { name, .. } => t!("make_confirm_vlan", name = name),
            Command::CreatePppoe { name, .. } => t!("make_confirm_pppoe", name = name),
            Command::CreateTunnel(spec) => t!("make_confirm_tunnel", name = spec.name),
            _ => return String::new(),
        }
        .into_owned()
    }
}

fn blame_bridge(refusal: Refusal) -> usize {
    match refusal {
        Refusal::BadName | Refusal::NameTaken => NAME,
        _ => FIRST_MEMBER,
    }
}

impl VirtualPanel {
    /// Names in use: an interface or a bridge with that name exists already.
    fn taken_names(&self) -> Vec<String> {
        let candidates = self.snapshot().map_or(&[][..], |s| &s.candidates[..]);
        self.links()
            .iter()
            .map(|l| l.name.clone())
            .chain(candidates.iter().map(|c| c.member.name.clone()))
            .collect()
    }

    pub(super) fn candidates(
        &self,
        wanted: impl Fn(&crate::model::Candidate) -> bool,
    ) -> Vec<Member> {
        let all = self.snapshot().map_or(&[][..], |s| &s.candidates[..]);
        all.iter()
            .filter(|c| !c.member.path.is_empty() && wanted(c))
            .map(|c| c.member.clone())
            .collect()
    }

    /// Opens the form to make a bridge out of the wired interfaces that are free: those
    /// that are not in a bridge or a bond already.
    pub(super) fn new_bridge(&mut self) {
        let wired = self.candidates(|c| c.base == Base::Wired && !c.taken);
        if wired.is_empty() {
            self.notice = Some(t!("no_free_interfaces").into_owned());
            return;
        }
        let mut rows = vec![
            OptionRow::text(t!("bridge_name"), "", name_char, MAX_NAME, ""),
            OptionRow::toggle(t!("bridge_stp"), true),
        ];
        rows.extend(
            wired
                .iter()
                .map(|m| OptionRow::toggle(m.name.clone(), false)),
        );
        let form = OptionForm::new(t!("bridge_title"), rows);
        self.maker = Some(Maker::Bridge { form, wired });
    }

    /// Opens the form to make a PPPoE connection over one of the wired interfaces. A
    /// connection that logs in is made over an interface that is not in a bridge or bond.
    pub(super) fn new_pppoe(&mut self) {
        let wired = self.candidates(|c| c.base == Base::Wired && !c.taken);
        if wired.is_empty() {
            self.notice = Some(t!("no_free_interfaces").into_owned());
            return;
        }
        let rows = vec![
            OptionRow::text(t!("pppoe_name"), "", label_char, make::MAX_LABEL, ""),
            OptionRow::choice(
                t!("pppoe_on"),
                wired.iter().map(|m| m.name.clone()).collect(),
                0,
            ),
            OptionRow::text(t!("pppoe_user"), "", label_char, make::MAX_TEXT, ""),
            OptionRow::secret(t!("pppoe_password"), make::MAX_TEXT, t!("pppoe_none")),
            OptionRow::text(
                t!("pppoe_service"),
                "",
                label_char,
                make::MAX_TEXT,
                t!("pppoe_any"),
            ),
        ];
        let form = OptionForm::new(t!("pppoe_title"), rows);
        self.maker = Some(Maker::Pppoe { form, wired });
    }
    /// Opens the form to make a VLAN on one of the interfaces that are free.
    pub(super) fn new_vlan(&mut self) {
        let parents = self.candidates(|c| !c.taken);
        if parents.is_empty() {
            self.notice = Some(t!("no_parents").into_owned());
            return;
        }
        let rows = vec![
            OptionRow::choice(
                t!("vlan_parent"),
                parents.iter().map(|m| m.name.clone()).collect(),
                0,
            ),
            OptionRow::text(t!("vlan_id"), "", digit, MAX_ID_DIGITS, ""),
            OptionRow::text(t!("vlan_name"), "", name_char, MAX_NAME, t!("vlan_auto")),
        ];
        let form = OptionForm::new(t!("vlan_title"), rows);
        self.maker = Some(Maker::Vlan { form, parents });
    }

    pub(super) fn answer_maker(&mut self, code: KeyCode) {
        let taken = self.taken_names();
        let Some(maker) = self.maker.as_mut() else {
            return;
        };
        match maker.form_mut().handle_key(code) {
            OptionOutcome::Open => {}
            OptionOutcome::Cancelled => self.maker = None,
            OptionOutcome::Review => match maker.command(&taken) {
                Ok(command) => maker.form_mut().ask(Maker::question(&command)),
                Err((row, reason)) => maker.form_mut().refuse(row, reason),
            },
            OptionOutcome::Apply => {
                if let Ok(command) = maker.command(&taken) {
                    self.maker = None;
                    self.send(command);
                }
            }
        }
    }
}
