//! The next boot, as `systemd-logind` keeps it. logind asks polkit itself, and the calls that
//! change something carry the flag that lets it prompt: they only come from a key press.

use zbus::{Connection, Proxy, proxy::MethodFlags};

const SERVICE: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const MAX_ENTRIES: usize = 128;
const MAX_ENTRY: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Next {
    /// The entries logind can boot into, by id.
    pub entries: Vec<String>,
    /// The entry chosen for the next boot only.
    pub entry: Option<String>,
    pub firmware_setup: bool,
    /// Whether this machine lets an entry, or the firmware setup, be chosen.
    pub can_entry: bool,
    pub can_setup: bool,
}

/// What can be asked of the next boot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Entry(String),
    FirmwareSetup,
    /// Takes back what was chosen.
    Nothing,
}

/// An id logind could be sent back: one plain line.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ENTRY && !id.chars().any(char::is_control)
}

async fn manager(conn: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(conn, SERVICE, PATH, MANAGER).await
}

/// `yes`, or `challenge`: it can be done after authenticating.
async fn can(logind: &Proxy<'_>, method: &str) -> bool {
    let answer: zbus::Result<String> = logind.call(method, &()).await;
    answer.is_ok_and(|a| a == "yes" || a == "challenge")
}

/// Reading asks for no password. What an older logind or loader does not have is left empty.
pub async fn next(conn: &Connection) -> zbus::Result<Next> {
    let logind = manager(conn).await?;
    // Fails when logind is not there; the rest is optional.
    logind
        .call::<_, _, String>("CanRebootToFirmwareSetup", &())
        .await?;
    let entries: Vec<String> = logind
        .get_property("BootLoaderEntries")
        .await
        .unwrap_or_default();
    let entry: String = logind
        .get_property("RebootToBootLoaderEntry")
        .await
        .unwrap_or_default();
    Ok(Next {
        entries: entries
            .into_iter()
            .filter(|e| plain(e))
            .take(MAX_ENTRIES)
            .collect(),
        entry: Some(entry).filter(|e| plain(e)),
        firmware_setup: logind
            .get_property("RebootToFirmwareSetup")
            .await
            .unwrap_or(false),
        can_entry: can(&logind, "CanRebootToBootLoaderEntry").await,
        can_setup: can(&logind, "CanRebootToFirmwareSetup").await,
    })
}

async fn ask<B>(logind: &Proxy<'_>, method: &str, body: &B) -> zbus::Result<()>
where
    B: zbus::export::serde::Serialize + zbus::zvariant::DynamicType,
{
    logind
        .call_with_flags::<_, _, ()>(method, MethodFlags::ALLOW_INTERACTIVE_AUTH, body)
        .await
        .map(|_| ())
}

pub async fn choose(conn: &Connection, choice: &Choice) -> zbus::Result<()> {
    let logind = manager(conn).await?;
    let entry = "SetRebootToBootLoaderEntry";
    let setup = "SetRebootToFirmwareSetup";
    match choice {
        Choice::Entry(id) if plain(id) => ask(&logind, entry, &(id.as_str(),)).await,
        Choice::Entry(_) => Err(zbus::Error::Failure("not an entry".into())),
        Choice::FirmwareSetup => ask(&logind, setup, &(true,)).await,
        Choice::Nothing => {
            let next = next(conn).await?;
            if next.entry.is_some() {
                ask(&logind, entry, &("",)).await?;
            }
            if next.firmware_setup {
                ask(&logind, setup, &(false,)).await?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
