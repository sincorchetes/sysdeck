//! The `org.sysdeck.Gpu1` D-Bus object.

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    gpu_power::{check, is_card_id},
    wire::ACTION_GPU_POWER_CAP,
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::hardware::Hardware;

pub struct GpuService<H, A, J> {
    hardware: H,
    authorizer: A,
    journal: J,
}

impl<H, A, J> GpuService<H, A, J> {
    pub fn new(hardware: H, authorizer: A, journal: J) -> Self {
        Self {
            hardware,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Gpu1")]
impl<H, A, J> GpuService<H, A, J>
where
    H: Hardware + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Limits the card at PCI address `card` to `watts`, if the chip takes that much.
    /// `interactive` allows asking the user to authenticate. Every request, refused ones
    /// included, is written to the journal.
    async fn set_power_cap(
        &self,
        card: String,
        watts: u32,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self.attempt(&card, watts, interactive, &header).await;
        let what = format!("card {} limited to {watts} W", printable(&card));
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Gives the card the limit its chip says is the default. It needs no authorization: the
    /// default is what the card had to begin with.
    async fn reset_power_cap(
        &self,
        card: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self.reset(&card);
        let what = format!("card {} back to its default limit", printable(&card));
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

impl<H: Hardware, A: Authorizer, J> GpuService<H, A, J> {
    /// The checks, in the order that asks for a password last: the card must be there and the
    /// limit inside what its chip says, then polkit must agree.
    async fn attempt(
        &self,
        card: &str,
        watts: u32,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        let found = self.find(card)?;
        check(&found, watts).map_err(|r| fdo::Error::InvalidArgs(r.to_string()))?;
        let about = Details::none().with("card", card).with("watts", watts);
        require_for(
            &self.authorizer,
            header,
            ACTION_GPU_POWER_CAP,
            &about,
            interactive,
        )
        .await?;
        self.hardware.write(card, watts).map_err(fdo::Error::Failed)
    }

    fn reset(&self, card: &str) -> fdo::Result<()> {
        let found = self.find(card)?;
        let default = found
            .default
            .ok_or_else(|| fdo::Error::NotSupported("this card gives no default limit".into()))?;
        self.hardware
            .write(card, default)
            .map_err(fdo::Error::Failed)
    }

    fn find(&self, card: &str) -> fdo::Result<sysdeck_core::gpu_power::Card> {
        if !is_card_id(card) {
            return Err(fdo::Error::InvalidArgs("not the address of a card".into()));
        }
        self.hardware
            .card(card)
            .ok_or_else(|| fdo::Error::NotSupported("no such card takes a limit".into()))
    }
}

/// What the caller gave, as something safe to put in the journal.
fn printable(text: &str) -> String {
    text.chars()
        .take(48)
        .map(|c| if c.is_ascii_graphic() { c } else { '?' })
        .collect()
}

#[cfg(test)]
mod tests;
