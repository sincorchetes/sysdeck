//! `org.bluez.Agent1` as BlueZ calls it: each question is admitted first (it comes from BlueZ,
//! and is about the device being paired), and only then put to the user.

use zbus::{Connection, ObjectPath, interface, message::Header};

use super::{Agent, Refusal, rejected};

#[interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    async fn request_pin_code(
        &self,
        device: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<String, Refusal> {
        self.admitted(&header, connection, Some(&device)).await?;
        self.pin_code(device).await
    }

    async fn display_pin_code(
        &self,
        device: ObjectPath<'_>,
        pincode: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        self.admitted(&header, connection, Some(&device)).await?;
        self.show_pin(device, pincode).await;
        Ok(())
    }

    async fn request_passkey(
        &self,
        device: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<u32, Refusal> {
        self.admitted(&header, connection, Some(&device)).await?;
        self.passkey(device).await
    }

    async fn display_passkey(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
        entered: u16,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        self.admitted(&header, connection, Some(&device)).await?;
        self.show_passkey(device, passkey, entered).await;
        Ok(())
    }

    async fn request_confirmation(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        self.admitted(&header, connection, Some(&device)).await?;
        self.confirmation(device, passkey).await
    }

    async fn request_authorization(
        &self,
        device: ObjectPath<'_>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(), Refusal> {
        self.admitted(&header, connection, Some(&device)).await?;
        self.authorization(device).await
    }

    /// Letting a device use a service is not part of pairing, and nothing here asks for
    /// it: it is refused.
    pub(super) fn authorize_service(
        &self,
        _device: ObjectPath<'_>,
        _uuid: String,
    ) -> Result<(), Refusal> {
        Err(rejected())
    }

    async fn cancel(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) {
        if self.admitted(&header, connection, None).await.is_ok() {
            self.take_down().await;
        }
    }
}
