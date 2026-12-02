//! Acting on a whole unit: restart it, stop it, freeze it, send a signal to every
//! process in it. systemd does all of it over D-Bus and asks polkit by itself
//! (`org.freedesktop.systemd1.manage-units`), so sysdeck needs no service of its own for
//! this: the call carries the flag that lets polkit ask the user for a password.

use zbus::{Error, OwnedObjectPath, Variant, fdo, proxy::MethodFlags};

use super::{ManagerProxy, ZbusSystemd};
use crate::limit::Limit;

/// How a start, stop or restart is queued: a job that replaces any queued for the unit.
const MODE: &str = "replace";
/// `KillUnit` signals every process of the unit's cgroup, not only the main one.
const WHO: &str = "all";
/// `SIGTERM`: the polite signal, as the first of the process menu.
const SIGTERM: i32 = 15;

/// What the menu of a unit offers: a fixed list, in the order it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitAction {
    Restart,
    Reload,
    Stop,
    Freeze,
    Thaw,
    Kill,
}

/// What a unit is, by the end of its name. Only these own a cgroup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    Service,
    Scope,
    Slice,
}

impl UnitKind {
    pub fn of(name: &str) -> Option<UnitKind> {
        [
            (".service", UnitKind::Service),
            (".scope", UnitKind::Scope),
            (".slice", UnitKind::Slice),
        ]
        .into_iter()
        .find_map(|(suffix, kind)| name.ends_with(suffix).then_some(kind))
    }
}

impl UnitAction {
    pub const ALL: [UnitAction; 6] = [
        UnitAction::Restart,
        UnitAction::Reload,
        UnitAction::Stop,
        UnitAction::Freeze,
        UnitAction::Thaw,
        UnitAction::Kill,
    ];

    /// What travels in the journal and in the tests, never a number.
    pub fn name(self) -> &'static str {
        match self {
            UnitAction::Restart => "restart",
            UnitAction::Reload => "reload",
            UnitAction::Stop => "stop",
            UnitAction::Freeze => "freeze",
            UnitAction::Thaw => "thaw",
            UnitAction::Kill => "kill",
        }
    }

    /// Whether to ask "are you sure" first: everything that interrupts something. Letting
    /// a frozen unit run again, and reloading, interrupt nothing.
    pub fn needs_confirmation(self) -> bool {
        !matches!(self, UnitAction::Thaw | UnitAction::Reload)
    }

    /// Whether the action makes sense for a unit of this kind. A slice is not a program:
    /// it has no main process to restart or reload, and stopping one stops everything in
    /// it, which is not what the menu is for.
    pub fn offered_for(self, kind: UnitKind) -> bool {
        match (kind, self) {
            (UnitKind::Service, _) => true,
            (UnitKind::Scope, UnitAction::Restart | UnitAction::Reload) => false,
            (UnitKind::Scope, _) => true,
            (UnitKind::Slice, UnitAction::Freeze | UnitAction::Thaw | UnitAction::Kill) => true,
            (UnitKind::Slice, _) => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitError {
    /// The action is not for this kind of unit, so systemd was not asked.
    NotOffered,
    /// The unit is not loaded any more.
    Gone,
    /// polkit refused, or the user cancelled the password.
    Denied,
    Failed(String),
}

impl std::fmt::Display for UnitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotOffered => f.write_str("that does not apply to this kind of unit"),
            Self::Gone => f.write_str("the unit is gone"),
            Self::Denied => f.write_str("the authorization was refused"),
            Self::Failed(reason) => write!(f, "systemd could not do it: {reason}"),
        }
    }
}

impl std::error::Error for UnitError {}

impl ZbusSystemd {
    /// Asks systemd to do `action` on the unit `name`. With `interactive` polkit may ask
    /// the user for a password; a call that is not the user's own key press passes
    /// `false`. Success means systemd took the request, not that the unit has finished
    /// changing: the tree shows it on its next reading.
    pub async fn control(
        &self,
        name: &str,
        action: UnitAction,
        interactive: bool,
    ) -> Result<(), UnitError> {
        let offered = UnitKind::of(name).is_some_and(|kind| action.offered_for(kind));
        if !offered {
            return Err(UnitError::NotOffered);
        }
        let flags = flags_for(interactive);
        let manager = ManagerProxy::new(&self.conn).await.map_err(error_of)?;
        let manager = manager.inner();
        let sent = match action {
            UnitAction::Restart => queue(manager, "RestartUnit", flags, name).await,
            UnitAction::Reload => queue(manager, "ReloadUnit", flags, name).await,
            UnitAction::Stop => queue(manager, "StopUnit", flags, name).await,
            UnitAction::Freeze => nothing(manager, "FreezeUnit", flags, &(name,)).await,
            UnitAction::Thaw => nothing(manager, "ThawUnit", flags, &(name,)).await,
            UnitAction::Kill => nothing(manager, "KillUnit", flags, &(name, WHO, SIGTERM)).await,
        };
        sent.map_err(error_of)
    }
}

impl ZbusSystemd {
    /// Sets `limit` on the unit `name` **until the next reboot**: the change is made to
    /// the running unit and written nowhere, so a configuration that is declarative (as on
    /// NixOS) stays the source of what is permanent. Like [`ZbusSystemd::control`], with
    /// `interactive` polkit may ask the user for a password.
    pub async fn limit(
        &self,
        name: &str,
        limit: Limit,
        interactive: bool,
    ) -> Result<(), UnitError> {
        if UnitKind::of(name).is_none() {
            return Err(UnitError::NotOffered);
        }
        let manager = ManagerProxy::new(&self.conn).await.map_err(error_of)?;
        let properties = vec![(limit.kind.property(), Variant::from(limit.raw()))];
        let body = (name, RUNTIME_ONLY, properties);
        nothing(
            manager.inner(),
            "SetUnitProperties",
            flags_for(interactive),
            &body,
        )
        .await
        .map_err(error_of)
    }
}

/// `SetUnitProperties` writes to the running unit alone, not to a drop-in file.
const RUNTIME_ONLY: bool = true;

pub(super) fn flags_for(interactive: bool) -> MethodFlags {
    if interactive {
        MethodFlags::ALLOW_INTERACTIVE_AUTH
    } else {
        MethodFlags::empty()
    }
}

/// A call that queues a job and answers with its path, which is of no use here.
async fn queue(
    manager: &zbus::Proxy<'_>,
    method: &'static str,
    flags: MethodFlags,
    name: &str,
) -> zbus::Result<()> {
    manager
        .call_with_flags::<_, _, OwnedObjectPath>(method, flags, &(name, MODE))
        .await
        .map(|_| ())
}

/// A call that answers with nothing.
async fn nothing<B>(
    manager: &zbus::Proxy<'_>,
    method: &'static str,
    flags: MethodFlags,
    body: &B,
) -> zbus::Result<()>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
{
    manager
        .call_with_flags::<_, _, ()>(method, flags, body)
        .await
        .map(|_| ())
}

const NO_SUCH_UNIT: &str = "org.freedesktop.systemd1.NoSuchUnit";

/// What a D-Bus error from systemd means for the user.
pub(super) fn error_of(error: Error) -> UnitError {
    match &error {
        Error::FDO(e) if matches!(**e, fdo::Error::AccessDenied(_)) => UnitError::Denied,
        Error::FDO(e) if matches!(**e, fdo::Error::InteractiveAuthorizationRequired(_)) => {
            UnitError::Denied
        }
        Error::MethodError(name, _, _) if name.as_str() == NO_SUCH_UNIT => UnitError::Gone,
        _ => UnitError::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests;
