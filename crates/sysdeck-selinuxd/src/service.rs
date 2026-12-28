//! The `org.sysdeck.Selinux1` D-Bus object.

use std::io;

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    grant,
    security::mac::valid_name,
    wire::{ACTION_SELINUX_BOOLEAN, ACTION_SELINUX_MODE},
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::{booleans::Booleans, enforcer::Enforcer};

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
    E: Enforcer + Booleans + Send + Sync + 'static,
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

    /// Has the boolean `name` of the SELinux policy hold `value` until the next boot, if polkit
    /// lets the caller and the boolean still has the value they were looking at (`seen_value`).
    /// `interactive` allows asking the user to authenticate. Every request, refused ones included,
    /// is written to the journal with who asked.
    async fn set_boolean(
        &self,
        name: &str,
        value: bool,
        seen_value: bool,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self
            .attempt_boolean(name, value, seen_value, interactive, &header)
            .await;
        // What is not a name of a boolean is not repeated in the journal: the caller sent it.
        let what = if valid_name(name) {
            format!(
                "set SELinux boolean {name} to {}",
                if value { "on" } else { "off" }
            )
        } else {
            "set something that is not a boolean of SELinux".to_owned()
        };
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

impl<E: Enforcer + Booleans, A: Authorizer, J> SelinuxService<E, A, J> {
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
        let mode = if enforcing { "enforcing" } else { "permissive" };
        let about = Details::none().with("mode", mode);
        let action = ACTION_SELINUX_MODE;
        require_for(&self.authorizer, header, action, &about, interactive).await?;
        self.confirm_seen(seen_enforcing)?;
        self.enforcer.set(enforcing).map_err(to_dbus_error)
    }

    /// The checks of a boolean, in the same order: that it is one and is not already as asked,
    /// that it is as the caller saw it, polkit, and the same look again right before writing. A
    /// boolean that waits for a commit is not touched, as committing would apply it too.
    async fn attempt_boolean(
        &self,
        name: &str,
        value: bool,
        seen_value: bool,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        if value == seen_value {
            return Err(fdo::Error::InvalidArgs(
                "that is the value the caller was looking at: nothing to change".into(),
            ));
        }
        self.confirm_boolean(name, seen_value)?;
        let state = if value { "on" } else { "off" };
        let about = Details::none().with("boolean", name).with("state", state);
        let action = ACTION_SELINUX_BOOLEAN;
        require_for(&self.authorizer, header, action, &about, interactive).await?;
        self.confirm_boolean(name, seen_value)?;
        self.enforcer
            .set_boolean(name, value)
            .map_err(to_dbus_error)
    }

    /// The boolean must exist, have the value the caller decided from, and wait for nothing, nor
    /// any other.
    fn confirm_boolean(&self, name: &str, seen_value: bool) -> fdo::Result<()> {
        let live = self.enforcer.boolean(name).map_err(to_dbus_error)?;
        if live.on != seen_value {
            return Err(fdo::Error::Failed(
                "the boolean changed meanwhile: look at it again".into(),
            ));
        }
        let waiting =
            live.on != live.pending || self.enforcer.others_pending(name).map_err(to_dbus_error)?;
        if waiting {
            return Err(fdo::Error::Failed(
                "another change of the policy is waiting to be committed: it would be applied too"
                    .into(),
            ));
        }
        Ok(())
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
        io::ErrorKind::NotFound => {
            fdo::Error::Failed("SELinux is not running here, or has no such boolean".into())
        }
        io::ErrorKind::InvalidInput => {
            fdo::Error::InvalidArgs("that is not the name of a boolean".into())
        }
        // The files of selinuxfs are the service's to write only with its grant. The policy
        // refusing the change reads the same from here, and the journal of the kernel tells them
        // apart.
        io::ErrorKind::PermissionDenied => grant::SELINUX.refused(),
        _ => fdo::Error::Failed(error.to_string()),
    }
}
