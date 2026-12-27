//! The `org.sysdeck.Fans1` D-Bus object.

use std::{sync::Arc, time::Instant};

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    fan::{self, is_fan_id},
    wire::ACTION_FANS_CONTROL,
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::{
    hardware::Hardware,
    holds::{HoldError, Holds},
};

pub struct FanService<H, A, J> {
    holds: Arc<Holds<H>>,
    authorizer: A,
    journal: J,
}

impl<H, A, J> FanService<H, A, J> {
    pub fn new(holds: Arc<Holds<H>>, authorizer: A, journal: J) -> Self {
        Self {
            holds,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Fans1")]
impl<H, A, J> FanService<H, A, J>
where
    H: Hardware + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Holds the fan called `fan` at `percent` for a while: it must be asked again before the
    /// lease ends, or the chip takes it back. `interactive` allows asking the user to
    /// authenticate. Every request, refused ones included, is written to the journal.
    async fn set_speed(
        &self,
        fan: String,
        percent: u32,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self.attempt(&fan, percent, interactive, &header).await;
        let what = format!("fan {} to {percent}%", printable(&fan));
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Gives the fan back to the chip. It needs no authorization: a fan is never kept for want
    /// of a password. It is written to the journal like the rest.
    async fn release(
        &self,
        fan: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = if is_fan_id(&fan) {
            self.holds.release(&fan).map_err(fdo::Error::Failed)
        } else {
            Err(fdo::Error::InvalidArgs("not the name of a fan".into()))
        };
        let what = format!("fan {} back to the chip", printable(&fan));
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

impl<H: Hardware, A: Authorizer, J> FanService<H, A, J> {
    /// The checks, in the order that asks for a password last: the fan and the speed must be
    /// possible, and polkit must agree; the rules about heat are the holds' own.
    async fn attempt(
        &self,
        fan: &str,
        percent: u32,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        if !is_fan_id(fan) {
            return Err(fdo::Error::InvalidArgs("not the name of a fan".into()));
        }
        let percent = u8::try_from(percent)
            .ok()
            .filter(|p| (fan::MIN_PERCENT..=100).contains(p))
            .ok_or_else(|| fdo::Error::InvalidArgs(fan::Refusal::OutOfRange.to_string()))?;
        let about = Details::none().with("fan", fan).with("percent", percent);
        require_for(
            &self.authorizer,
            header,
            ACTION_FANS_CONTROL,
            &about,
            interactive,
        )
        .await?;
        self.holds
            .hold(fan, percent, Instant::now())
            .map_err(to_dbus_error)
    }
}

/// What the caller gave, as something safe to put in the journal.
fn printable(text: &str) -> String {
    text.chars()
        .take(48)
        .map(|c| if c.is_ascii_graphic() { c } else { '?' })
        .collect()
}

fn to_dbus_error(error: HoldError) -> fdo::Error {
    match error {
        HoldError::Refused(reason) => fdo::Error::NotSupported(reason.to_string()),
        HoldError::Failed(reason) => fdo::Error::Failed(reason),
    }
}

#[cfg(test)]
mod tests;
