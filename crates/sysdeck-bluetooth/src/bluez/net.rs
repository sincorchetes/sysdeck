//! The commands of `Bluez` that go through NetworkManager as well: sharing the connection
//! and using the network of a phone.

use super::*;

impl Bluez {
    pub(super) async fn share(&self, adapter: &str, on: bool) -> Result<(), String> {
        object(adapter)?;
        let network = Network::new(&self.connection);
        if on {
            network.start_sharing(adapter).await
        } else {
            network.stop_sharing(adapter).await
        }
    }

    pub(super) async fn use_network(
        &self,
        device: &str,
        address: &str,
        name: &str,
        on: bool,
    ) -> Result<(), String> {
        object(device)?;
        Network::new(&self.connection)
            .use_network(address, name, on)
            .await
    }
}
