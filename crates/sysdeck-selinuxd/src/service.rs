//! The `org.sysdeck.Selinux1` D-Bus object.

use std::io;

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, require};
use sysdeck_core::wire::ACTION_SELINUX_MODE;
use zbus::{Connection, fdo, interface, message::Header};

use crate::enforcer::Enforcer;

pub struct SelinuxService<E, A, J> {
    enforcer: E,
    authorizer: A,
    journal: J,
}

impl<E, A, J> SelinuxService<E, A, J> {
    pub fn new(enforcer: E, authorizer: A, journal: J) -> Self {
        Self {
            enforcer,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Selinux1")]
impl<E, A, J> SelinuxService<E, A, J>
where
    E: Enforcer + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Has SELinux enforce, or only log what it would refuse, until the next boot, if polkit lets
    /// the caller and the mode is still the one they were looking at (`seen_enforcing`).
    /// `interactive` allows asking the user to authenticate. Every request, refused ones
    /// included, is written to the journal with who asked.
    async fn set_mode(
        &self,
        enforcing: bool,
        seen_enforcing: bool,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self
            .attempt(enforcing, seen_enforcing, interactive, &header)
            .await;
        let what = format!(
            "set SELinux to {}",
            if enforcing { "enforcing" } else { "permissive" }
        );
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

impl<E: Enforcer, A: Authorizer, J> SelinuxService<E, A, J> {
    /// The checks, in the order that asks for a password last: the mode is not what the caller saw
    /// (nothing is asked then), polkit agrees, and, as authenticating takes time, the mode is
    /// looked at again right before it is written.
    async fn attempt(
        &self,
        enforcing: bool,
        seen_enforcing: bool,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        if enforcing == seen_enforcing {
            return Err(fdo::Error::InvalidArgs(
                "that is the mode the caller was looking at: nothing to change".into(),
            ));
        }
        self.confirm_seen(seen_enforcing)?;
        require(&self.authorizer, header, ACTION_SELINUX_MODE, interactive).await?;
        self.confirm_seen(seen_enforcing)?;
        self.enforcer.set(enforcing).map_err(to_dbus_error)
    }

    /// The mode must still be the one the caller decided from.
    fn confirm_seen(&self, seen_enforcing: bool) -> fdo::Result<()> {
        let live = self.enforcer.enforcing().map_err(to_dbus_error)?;
        if live == seen_enforcing {
            Ok(())
        } else {
            Err(fdo::Error::Failed(
                "the mode of SELinux changed meanwhile: look at it again".into(),
            ))
        }
    }
}

fn to_dbus_error(error: io::Error) -> fdo::Error {
    match error.kind() {
        io::ErrorKind::NotFound => fdo::Error::Failed("SELinux is not running here".into()),
        io::ErrorKind::PermissionDenied => {
            fdo::Error::AccessDenied("the kernel does not let the service change the mode".into())
        }
        _ => fdo::Error::Failed(error.to_string()),
    }
}
