//! The contract of the clipboard history (`sysdeck-clipboardd`, `org.sysdeck.Clipboard1` on the
//! session bus): its names and its proxy. **Every method is for the programs of sysdeck where the
//! user acts** (the bar, the search box, the panel); any other program is answered `NotOwner`.
//! What it tells of an entry is its id and its label, never its content (`docs/design/clipboard.md`).

pub const NAME: &str = "org.sysdeck.Clipboard1";
pub const PATH: &str = "/org/sysdeck/Clipboard1";

/// What `List` says of an entry: id, label (`IMAGE 1920×1080` for an image) and whether it is an
/// image.
pub type Row = (u64, String, bool);

#[zbus::proxy(
    interface = "org.sysdeck.Clipboard1",
    default_service = "org.sysdeck.Clipboard1",
    default_path = "/org/sysdeck/Clipboard1"
)]
pub trait Clipboard {
    /// The newest `most` entries, newest first.
    fn list(&self, most: u32) -> zbus::Result<Vec<Row>>;
    /// Puts the entry back on the clipboard.
    fn select(&self, id: u64) -> zbus::Result<()>;
    fn delete(&self, id: u64) -> zbus::Result<()>;
    fn clear(&self) -> zbus::Result<()>;
    fn set_paused(&self, paused: bool) -> zbus::Result<()>;
    fn paused(&self) -> zbus::Result<bool>;
    /// Reads the settings again and applies them (the limits, images, pause). With the history
    /// turned off, it clears what it has and the service ends.
    fn reload(&self) -> zbus::Result<()>;

    /// The history was cleared, an entry was deleted, or it was paused or resumed. A new copy is
    /// not told: it would say what the user copies to whoever listens.
    #[zbus(signal)]
    fn changed(&self) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_contract() {
        assert_eq!(NAME, "org.sysdeck.Clipboard1");
        assert_eq!(PATH, "/org/sysdeck/Clipboard1");
    }
}
