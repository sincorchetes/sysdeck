//! The `org.sysdeck.Logind1` D-Bus object.

use std::{io, path::PathBuf};

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{logind_dropin::Dropin, own_file, wire::ACTION_LOGIND};
use zbus::{Connection, fdo, interface, message::Header};

pub struct LogindService<A, J> {
    path: PathBuf,
    authorizer: A,
    journal: J,
}

impl<A, J> LogindService<A, J> {
    pub fn new(path: impl Into<PathBuf>, authorizer: A, journal: J) -> Self {
        Self {
            path: path.into(),
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Logind1")]
impl<A, J> LogindService<A, J>
where
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Writes what logind does with the lid and idleness; all empty leaves it as it was
    /// without sysdeck. No text of the caller reaches the file.
    #[allow(clippy::too_many_arguments)]
    async fn write(
        &self,
        lid: String,
        lid_on_mains: String,
        idle: String,
        idle_minutes: u16,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let accepted = Dropin::from_wire(&lid, &lid_on_mains, &idle, idle_minutes);
        // What is refused is not repeated in the journal: it is whatever the caller sent.
        let what = match &accepted {
            Some(dropin) => {
                let list: Vec<_> = dropin
                    .settings()
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect();
                format!("write logind settings: {}", list.join(" "))
            }
            None => "write logind settings that are not allowed".to_owned(),
        };
        let result = self.decide(accepted, interactive, &header).await;
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

impl<A: Authorizer, J: Journal> LogindService<A, J> {
    async fn decide(
        &self,
        accepted: Option<Dropin>,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        let dropin = accepted
            .ok_or_else(|| fdo::Error::InvalidArgs("those are not settings of sysdeck".into()))?;
        let about = about(&dropin);
        require_for(&self.authorizer, header, ACTION_LOGIND, &about, interactive).await?;
        own_file::replace(&self.path, &dropin.render()).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => fdo::Error::AccessDenied(
                "the file of sysdeck is missing or not its own: run \
                 systemd-tmpfiles --create sysdeck.conf"
                    .into(),
            ),
            _ => fdo::Error::Failed(e.to_string()),
        })
    }
}

/// What the question to polkit says: what the lid does, on battery and on mains power, and what
/// idleness does and after how long. What the settings leave to logind is said as `default`.
fn about(dropin: &Dropin) -> Details {
    let settings = dropin.settings();
    let of = |key: &str| {
        let found = settings.iter().find(|(name, _)| *name == key);
        found
            .map_or("default", |(_, value)| value.as_str())
            .to_owned()
    };
    Details::none()
        .with("lid", of("HandleLidSwitch"))
        .with("lid_on_mains", of("HandleLidSwitchExternalPower"))
        .with("idle", of("IdleAction"))
        .with("idle_after", of("IdleActionSec"))
}
