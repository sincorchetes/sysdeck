//! The `org.sysdeck.Power1` D-Bus object.

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    battery_charge::Mode,
    power_profile::Profile,
    power_saving::Saving,
    wire::{ACTION_POWER_APPLY, ACTION_POWER_CHARGE, ACTION_POWER_SAVING},
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::applier::{Applier, ApplyError};

pub struct PowerService<P, A, J> {
    applier: P,
    authorizer: A,
    journal: J,
}

impl<P, A, J> PowerService<P, A, J> {
    pub fn new(applier: P, authorizer: A, journal: J) -> Self {
        Self {
            applier,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Power1")]
impl<P, A, J> PowerService<P, A, J>
where
    P: Applier + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Applies the profile called `profile` if it is one of ours, polkit lets the caller and
    /// it applies to this machine. `interactive` allows asking the user to authenticate.
    /// Every request, refused ones included, is written to the journal with who asked.
    async fn apply_profile(
        &self,
        profile: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self.attempt(&profile, interactive, &header).await;
        let what = format!("power profile {}", crate::service::printable(&profile));
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Switches the saving called `saving` on or off if it is one of ours and polkit lets the
    /// caller. Every request is written to the journal with who asked.
    async fn set_saving(
        &self,
        saving: String,
        on: bool,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self.attempt_saving(&saving, on, interactive, &header).await;
        let what = format!(
            "power saving {} {}",
            crate::service::printable(&saving),
            if on { "on" } else { "off" }
        );
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Chooses how the battery is charged if `mode` is one of ours and polkit lets the caller.
    /// Every request is written to the journal with who asked.
    async fn set_charge(
        &self,
        mode: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self.attempt_charge(&mode, interactive, &header).await;
        let what = format!("battery charge {}", crate::service::printable(&mode));
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

impl<P: Applier, A: Authorizer, J> PowerService<P, A, J> {
    /// As `attempt`: the name must be one of ours before polkit is asked.
    async fn attempt_charge(
        &self,
        mode: &str,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        let about = Details::none().with("mode", mode);
        let mode = Mode::from_key(mode)
            .ok_or_else(|| fdo::Error::InvalidArgs("not a charge mode of sysdeck".into()))?;
        require_for(
            &self.authorizer,
            header,
            ACTION_POWER_CHARGE,
            &about,
            interactive,
        )
        .await?;
        self.applier
            .set_charge(mode)
            .map(|_| ())
            .map_err(to_dbus_error)
    }

    /// As `attempt`: the name must be one of ours before polkit is asked.
    async fn attempt_saving(
        &self,
        saving: &str,
        on: bool,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        let about = Details::none()
            .with("saving", saving)
            .with("state", if on { "on" } else { "off" });
        let saving = Saving::from_key(saving)
            .ok_or_else(|| fdo::Error::InvalidArgs("not a power saving of sysdeck".into()))?;
        require_for(
            &self.authorizer,
            header,
            ACTION_POWER_SAVING,
            &about,
            interactive,
        )
        .await?;
        self.applier
            .set_saving(saving, on)
            .map(|_| ())
            .map_err(to_dbus_error)
    }

    /// The checks, in the order that asks for a password last: the profile must be one of
    /// ours, and polkit must agree.
    async fn attempt(
        &self,
        profile: &str,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        let about = Details::none().with("profile", profile);
        let profile = Profile::from_key(profile)
            .ok_or_else(|| fdo::Error::InvalidArgs("not a power profile of sysdeck".into()))?;
        require_for(
            &self.authorizer,
            header,
            ACTION_POWER_APPLY,
            &about,
            interactive,
        )
        .await?;
        self.applier
            .apply(profile)
            .map(|_| ())
            .map_err(to_dbus_error)
    }
}

/// What the caller gave, as something safe to put in the journal.
fn printable(text: &str) -> String {
    text.chars()
        .take(32)
        .map(|c| if c.is_ascii_graphic() { c } else { '?' })
        .collect()
}

fn to_dbus_error(error: ApplyError) -> fdo::Error {
    match error {
        ApplyError::Refused(reason) => fdo::Error::NotSupported(reason.to_string()),
        ApplyError::Failed(reason) => fdo::Error::Failed(reason),
    }
}

#[cfg(test)]
mod tests;
