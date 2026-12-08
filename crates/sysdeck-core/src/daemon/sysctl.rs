//! The client of `sysdeck-sysctld`.

use zbus::Connection;

use crate::sysctl::Settings;

// The literals must match `wire::{SYSCTL_NAME, SYSCTL_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Sysctl1",
    default_service = "org.sysdeck.Sysctl1",
    default_path = "/org/sysdeck/Sysctl1"
)]
trait Sysctl {
    fn write(
        &self,
        profile: &str,
        settings: &[(&str, &str)],
        interactive: bool,
    ) -> zbus::Result<()>;
}

/// Has the file `systemd-sysctl` reads hold these settings; none empties it. `interactive` lets
/// the service ask for the password; it is only true when the request comes from a key press.
pub async fn write_sysctl(
    conn: &Connection,
    profile: &str,
    settings: &Settings,
    interactive: bool,
) -> zbus::Result<()> {
    let pairs: Vec<_> = settings
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let sysctl = SysctlProxy::new(conn).await?;
    sysctl.write(profile, &pairs, interactive).await
}
