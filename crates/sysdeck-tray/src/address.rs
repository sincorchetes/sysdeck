//! Where an item of the tray lives on the bus. What an app registers is untrusted: it is
//! checked before it is used to open a proxy.

use zbus::names::BusName;

/// The longest name or path kept.
const MOST: usize = 255;
/// Where an item that says only its name is looked for.
const DEFAULT_PATH: &str = "/StatusNotifierItem";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Address {
    /// The name on the bus of the app.
    pub name: String,
    /// The object of the item, which starts with `/`.
    pub path: String,
}

impl Address {
    /// What an app passes to `RegisterStatusNotifierItem`: its name (the item is then at the
    /// usual path), or the path of the item (its name is that of the one who called, `sender`).
    pub fn registered(service: &str, sender: &str) -> Option<Self> {
        let (name, path) = if service.starts_with('/') {
            (sender, service)
        } else {
            (service, DEFAULT_PATH)
        };
        Self::checked(name, path)
    }

    /// What the watcher lists: the name followed by the path, as KDE writes it.
    pub fn listed(item: &str) -> Option<Self> {
        let at = item.find('/')?;
        Self::checked(&item[..at], &item[at..])
    }

    /// The name followed by the path.
    pub fn listing(&self) -> String {
        format!("{}{}", self.name, self.path)
    }

    fn checked(name: &str, path: &str) -> Option<Self> {
        let valid = name.len() <= MOST
            && path.len() <= MOST
            && BusName::try_from(name).is_ok()
            && zbus::ObjectPath::try_from(path).is_ok();
        valid.then(|| Self {
            name: name.to_owned(),
            path: path.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_alone_is_at_the_usual_path() {
        let address = Address::registered("org.app.Tray", ":1.5").unwrap();
        assert_eq!(address.path, "/StatusNotifierItem");
        assert_eq!(address.name, "org.app.Tray");
    }

    #[test]
    fn a_path_alone_belongs_to_whoever_sent_it() {
        let address = Address::registered("/org/ayatana/item/1", ":1.5").unwrap();
        assert_eq!(address.name, ":1.5");
        assert_eq!(address.path, "/org/ayatana/item/1");
    }

    #[test]
    fn what_is_not_a_name_or_a_path_is_refused() {
        assert_eq!(Address::registered("", ":1.5"), None);
        assert_eq!(Address::registered("not a name", ":1.5"), None);
        assert_eq!(Address::registered("/bad//path", ":1.5"), None);
        assert_eq!(Address::registered(&"a.".repeat(200), ":1.5"), None);
        assert_eq!(Address::registered("/x", "nonsense name"), None);
    }

    #[test]
    fn what_is_listed_comes_back_the_same() {
        let address = Address::registered("org.app.Tray", ":1.5").unwrap();
        assert_eq!(Address::listed(&address.listing()), Some(address));
        assert_eq!(Address::listed("no-path"), None);
    }
}
