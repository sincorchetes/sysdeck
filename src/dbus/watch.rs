//! Live unit updates from systemd's `PropertiesChanged` signals.

use futures_util::{Stream, StreamExt, stream::select_all};

use super::{ManagerProxy, UnitProxy, ZbusSystemd};

impl ZbusSystemd {
    /// Yields `()` each time the `ActiveState` of any of `units` changes.
    ///
    /// Call it once per connection: it subscribes the connection to systemd's
    /// unit signals, which systemd only emits to subscribed clients.
    pub async fn watch_active_state(
        &self,
        units: &[&str],
    ) -> zbus::Result<impl Stream<Item = ()> + Unpin + use<>> {
        let manager = ManagerProxy::new(&self.conn).await?;
        manager.subscribe().await?;

        let mut streams = Vec::with_capacity(units.len());
        for unit in units {
            let path = manager.load_unit(unit).await?;
            let proxy = UnitProxy::builder(&self.conn).path(path).build().await?;
            streams.push(proxy.receive_active_state_changed().await.map(|_| ()));
        }
        Ok(select_all(streams))
    }
}
