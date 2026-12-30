//! `org.kde.StatusNotifierWatcher`: where the apps of the session register their items. The
//! bar serves it when no one else does; with another one on the bus (a desktop's own) the host
//! follows that one instead.

use zbus::fdo;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, interface};

use crate::address::Address;

pub const NAME: &str = "org.kde.StatusNotifierWatcher";
pub const PATH: &str = "/StatusNotifierWatcher";
/// The most items kept: an app that registers without end cannot fill memory.
pub const MOST_ITEMS: usize = 32;
/// The most items of one connection, so that one app does not take the whole tray (finding
/// A-51 of the audit of 2026-12-29).
pub const MOST_PER_OWNER: usize = 4;
/// The most hosts kept.
const MOST_HOSTS: usize = 8;

struct Entry {
    address: Address,
    /// Who owns the name, which is what goes when the app does.
    owner: String,
}

#[derive(Default)]
pub struct Watcher {
    items: Vec<Entry>,
    hosts: Vec<String>,
}

impl Watcher {
    pub fn listings(&self) -> Vec<String> {
        self.items.iter().map(|e| e.address.listing()).collect()
    }

    /// An owner left the bus: what it registered goes. Says the listings that went.
    pub fn forget(&mut self, owner: &str) -> Vec<String> {
        let gone: Vec<String> = self
            .items
            .iter()
            .filter(|e| e.owner == owner)
            .map(|e| e.address.listing())
            .collect();
        self.items.retain(|e| e.owner != owner);
        self.hosts.retain(|h| h != owner);
        gone
    }
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &mut self,
        service: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let sender = header.sender().map_or("", |s| s.as_str());
        let address = Address::registered(service, sender)
            .ok_or_else(|| fdo::Error::InvalidArgs("not an item".into()))?;
        let owner = fdo::DBusProxy::new(connection)
            .await?
            .get_name_owner(address.name.as_str().try_into()?)
            .await?
            .to_string();
        // An app registers its own item, not one of a name that another holds.
        if owner != sender {
            return Err(fdo::Error::AccessDenied("not your name".into()));
        }
        if self.items.iter().any(|e| e.address == address) {
            return Ok(());
        }
        let of_owner = self.items.iter().filter(|e| e.owner == owner).count();
        if self.items.len() >= MOST_ITEMS || of_owner >= MOST_PER_OWNER {
            return Err(fdo::Error::LimitsExceeded("too many items".into()));
        }
        let listing = address.listing();
        self.items.push(Entry { address, owner });
        Self::status_notifier_item_registered(&emitter, &listing).await?;
        Ok(())
    }

    async fn register_status_notifier_host(
        &mut self,
        service: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let sender = header.sender().map_or("", |s| s.as_str());
        if self.hosts.len() >= MOST_HOSTS || service.len() > 255 || sender.is_empty() {
            return Err(fdo::Error::LimitsExceeded("too many hosts".into()));
        }
        if !self.hosts.iter().any(|h| h == sender) {
            self.hosts.push(sender.to_owned());
            Self::status_notifier_host_registered(&emitter).await?;
        }
        Ok(())
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.listings()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        !self.hosts.is_empty()
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    pub async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}
