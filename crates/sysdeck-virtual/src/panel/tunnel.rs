//! What the key that makes tunnels does: the form, its checks and the command.

use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionRow};

use super::{VirtualPanel, make::Maker};
use crate::{
    make::{self, MAX_NAME, Refusal},
    model::{Member, Tunnel},
    nm::{Command, TunnelSpec, create_refusal},
};

/// The rows, in the order of the form.
const KIND: usize = 0;
const NAME: usize = 1;
const LOCAL: usize = 2;
const REMOTE: usize = 3;
const VNI: usize = 4;
const PARENT: usize = 5;
/// Longest address typed: four groups of three digits and three dots.
const MAX_ADDRESS: usize = 15;
/// Longest id typed: 16777215 has eight digits.
const MAX_VNI_DIGITS: usize = 8;

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

fn address_char(c: char) -> bool {
    c.is_ascii_digit() || c == '.'
}

fn digit(c: char) -> bool {
    c.is_ascii_digit()
}

fn kind_name(tunnel: Tunnel) -> String {
    match tunnel {
        Tunnel::Gre => "GRE",
        Tunnel::Ipip => "IPIP",
        Tunnel::Vxlan => "VXLAN",
    }
    .into()
}

/// The form for a tunnel that can go over one of `parents`, or over none.
pub(super) fn form(parents: &[Member]) -> OptionForm {
    let mut over = vec![t!("tunnel_no_parent").into_owned()];
    over.extend(parents.iter().map(|m| m.name.clone()));
    let rows = vec![
        OptionRow::choice(
            t!("tunnel_kind"),
            Tunnel::ALL.iter().map(|t| kind_name(*t)).collect(),
            0,
        ),
        OptionRow::text(t!("tunnel_name"), "", name_char, MAX_NAME, ""),
        OptionRow::text(
            t!("tunnel_local"),
            "",
            address_char,
            MAX_ADDRESS,
            t!("tunnel_by_route"),
        ),
        OptionRow::text(t!("tunnel_remote"), "", address_char, MAX_ADDRESS, ""),
        OptionRow::text(
            t!("tunnel_vni"),
            "",
            digit,
            MAX_VNI_DIGITS,
            t!("tunnel_vxlan_only"),
        ),
        OptionRow::choice(t!("tunnel_over"), over, 0),
    ];
    OptionForm::new(t!("tunnel_title"), rows)
}

/// The command for what the rows say, or the row to blame and why not.
pub(super) fn command(
    form: &OptionForm,
    parents: &[Member],
    taken: &[String],
) -> Result<Command, (usize, String)> {
    let tunnel = Tunnel::ALL[form.chosen(KIND).min(Tunnel::ALL.len() - 1)];
    let (name, local, remote) = (form.typed(NAME), form.typed(LOCAL), form.typed(REMOTE));
    let id: u32 = form.typed(VNI).parse().unwrap_or(0);
    make::check_tunnel(tunnel, name, local, remote, id, taken).map_err(|refusal| {
        let row = match refusal {
            Refusal::BadAddress if !local.is_empty() && remote.is_empty() => LOCAL,
            Refusal::BadAddress | Refusal::NoRemote => REMOTE,
            Refusal::BadVni => VNI,
            _ => NAME,
        };
        (row, create_refusal(refusal))
    })?;
    // The first choice of "over" is none; the others are the interfaces, in order.
    let parent = form
        .chosen(PARENT)
        .checked_sub(1)
        .and_then(|at| parents.get(at))
        .cloned();
    Ok(Command::CreateTunnel(TunnelSpec {
        tunnel,
        name: name.to_owned(),
        parent,
        local: local.to_owned(),
        remote: remote.to_owned(),
        id,
    }))
}

impl VirtualPanel {
    /// Opens the form to make a tunnel, over one of the interfaces that are free or over none.
    pub(super) fn new_tunnel(&mut self) {
        let parents = self.candidates(|c| !c.taken);
        let form = form(&parents);
        self.maker = Some(Maker::Tunnel { form, parents });
    }
}
