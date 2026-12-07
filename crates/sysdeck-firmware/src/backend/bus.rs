//! D-Bus client for `org.freedesktop.fwupd` (system bus, path `/`).
//!
//! `fwupd` runs as a system service, enforces polkit itself (`org.freedesktop.fwupd.*`), and
//! verifies JCAT / PKCS#7 cryptographic signatures on metadata and `.cab` file descriptors passed
//! over D-Bus. State-changing methods set `ALLOW_INTERACTIVE_AUTH` (only from deliberate key
//! presses) and re-verify `DevicePin` + AC/battery barriers right before flashing.

use std::{
    collections::HashMap, fs::File, num::NonZeroUsize, path::PathBuf, sync::Arc, time::Duration,
};

use futures_util::{StreamExt, future::BoxFuture};
use sysdeck_core::power_profile::sysfs::supply;
use tokio::sync::{OnceCell, mpsc};
use zbus::{
    Connection, Fd, MatchRule, MessageStream, Proxy, Variant,
    fdo::PropertiesProxy,
    message::Type,
    names::InterfaceName,
    proxy::{CacheProperties, MethodFlags},
};

use super::{
    Action, Firmware, LivePayloads, PayloadSource, Trouble,
    error::{denial_trouble, trouble},
    parse::{Dict, parse_daemon, parse_devices, parse_releases, parse_remotes},
};
use crate::{
    model::{DaemonInfo, FirmwareDevice, Remote, Snapshot, clean},
    safety::{self, DevicePin, valid_fwupd_id},
};

pub(super) const SERVICE: &str = "org.freedesktop.fwupd";
pub(super) const PATH: &str = "/";
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

pub struct Bus {
    connection: OnceCell<Connection>,
    sysfs_root: PathBuf,
    payloads: Arc<dyn PayloadSource>,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            connection: OnceCell::new(),
            sysfs_root: "/sys".into(),
            payloads: Arc::new(LivePayloads),
        }
    }
}

impl Bus {
    #[cfg(test)]
    pub fn over(
        connection: Connection,
        sysfs_root: PathBuf,
        payloads: Arc<dyn PayloadSource>,
    ) -> Self {
        let cell = OnceCell::new();
        let _ = cell.set(connection);
        Self {
            connection: cell,
            sysfs_root,
            payloads,
        }
    }

    async fn connect(&self) -> Result<&Connection, Trouble> {
        self.connection
            .get_or_try_init(Connection::system)
            .await
            .map_err(|e| Trouble::Other(clean(&e.to_string())))
    }

    async fn proxy(&self) -> Result<Proxy<'_>, Trouble> {
        let conn = self.connect().await?;
        Proxy::new(conn, SERVICE, PATH, SERVICE)
            .await
            .map_err(trouble)
    }

    async fn read_core(&self) -> Result<(DaemonInfo, Vec<FirmwareDevice>, Vec<Remote>), Trouble> {
        let conn = self.connect().await?;
        let proxy = self.proxy().await?;
        let raw_devs: Vec<Dict> = proxy.call("GetDevices", &()).await.map_err(trouble)?;
        let raw_remotes: Vec<Dict> = proxy.call("GetRemotes", &()).await.unwrap_or_default();
        let props = PropertiesProxy::builder(conn)
            .destination(SERVICE)
            .path(PATH)
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .map_err(trouble)?
            .get_all(InterfaceName::from_static_str_unchecked(SERVICE))
            .await
            .unwrap_or_default();
        let sys_root = self.sysfs_root.clone();
        let on_battery = tokio::task::spawn_blocking(move || supply(&sys_root).on_battery)
            .await
            .unwrap_or(false);
        Ok((
            parse_daemon(&props, on_battery),
            parse_devices(raw_devs),
            parse_remotes(raw_remotes),
        ))
    }

    async fn verify_pin_fresh(&self, pin: &DevicePin, for_flash: bool) -> Result<(), Trouble> {
        let (daemon, devices, _) = self.read_core().await?;
        let live = devices
            .iter()
            .find(|d| d.device_id == pin.device_id)
            .ok_or_else(|| Trouble::Other("firmware device is no longer present".into()))?;
        if !pin.matches(live) {
            return Err(Trouble::Other(
                "device firmware version changed before confirmation; aborted".into(),
            ));
        }
        if for_flash {
            if live.is_locked() {
                return Err(Trouble::Other("device is locked; unlock it first".into()));
            }
            if !live.is_updatable() {
                return Err(Trouble::Other(
                    "device is no longer marked updatable".into(),
                ));
            }
            safety::check_power_for_flash(&daemon, live).map_err(denial_trouble)?;
        }
        Ok(())
    }

    async fn install_fd(&self, device_id: &str, cab: File) -> Result<(), Trouble> {
        let opts: HashMap<&str, Variant<'_>> =
            HashMap::from([("reason", Variant::from("user-action"))]);
        self.proxy()
            .await?
            .call_with_flags::<_, _, ()>(
                "Install",
                MethodFlags::ALLOW_INTERACTIVE_AUTH,
                &(device_id, Fd::from(&cab), opts),
            )
            .await
            .map(|_| ())
            .map_err(trouble)
    }

    async fn refresh_all(&self) -> Result<(), Trouble> {
        let (_, _, remotes) = self.read_core().await?;
        let targets: Vec<Remote> = remotes.into_iter().filter(Remote::can_refresh).collect();
        if targets.is_empty() {
            return Err(Trouble::Other(
                "no enabled download remotes configured in fwupd".into(),
            ));
        }
        let proxy = self.proxy().await?;
        for remote in targets {
            let payloads = Arc::clone(&self.payloads);
            let (meta_u, sig_u) = (remote.metadata_uri.clone(), remote.signature_uri.clone());
            let (data_f, sig_f) =
                tokio::task::spawn_blocking(move || payloads.metadata_pair(&meta_u, &sig_u))
                    .await
                    .map_err(|e| Trouble::Other(clean(&e.to_string())))?
                    .map_err(|e| Trouble::Other(clean(&e)))?;
            proxy
                .call_with_flags::<_, _, ()>(
                    "UpdateMetadata",
                    MethodFlags::ALLOW_INTERACTIVE_AUTH,
                    &(remote.id.as_str(), Fd::from(&data_f), Fd::from(&sig_f)),
                )
                .await
                .map_err(trouble)?;
        }
        Ok(())
    }
}

impl Firmware for Bus {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(async move {
            let (daemon, mut devices, remotes) = self.read_core().await?;
            let proxy = self.proxy().await?;
            for dev in &mut devices {
                if !dev.is_updatable() {
                    continue;
                }
                if let Ok(raw) = proxy
                    .call::<_, _, Vec<Dict>>("GetUpgrades", &(&dev.device_id,))
                    .await
                {
                    dev.upgrades = parse_releases(raw);
                }
            }
            Ok(Snapshot {
                daemon,
                devices,
                remotes,
            })
        })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            match action {
                Action::RefreshMetadata => self.refresh_all().await,
                Action::Upgrade { pin, download_uri } => {
                    self.verify_pin_fresh(&pin, true).await?;
                    let payloads = Arc::clone(&self.payloads);
                    let cab =
                        tokio::task::spawn_blocking(move || payloads.remote_cab(&download_uri))
                            .await
                            .map_err(|e| Trouble::Other(clean(&e.to_string())))?
                            .map_err(|e| Trouble::Other(clean(&e)))?;
                    // Re-verify power/version once more after the download finishes!
                    self.verify_pin_fresh(&pin, true).await?;
                    self.install_fd(&pin.device_id, cab).await
                }
                Action::InstallLocal { pin, cab_path } => {
                    self.verify_pin_fresh(&pin, true).await?;
                    let payloads = Arc::clone(&self.payloads);
                    let cab = tokio::task::spawn_blocking(move || payloads.local_cab(&cab_path))
                        .await
                        .map_err(|e| Trouble::Other(clean(&e.to_string())))?
                        .map_err(|e| Trouble::Other(clean(&e)))?;
                    self.install_fd(&pin.device_id, cab).await
                }
                Action::Activate { pin } => {
                    self.verify_pin_fresh(&pin, false).await?;
                    self.call_device("Activate", &pin.device_id).await
                }
                Action::Unlock { pin } => {
                    self.verify_pin_fresh(&pin, false).await?;
                    self.call_device("Unlock", &pin.device_id).await
                }
                Action::Verify { device_id } => self.call_device("Verify", &device_id).await,
                Action::ClearResults { device_id } => {
                    self.call_device("ClearResults", &device_id).await
                }
            }
        })
    }

    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            let conn = self.connect().await?;
            let rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(SERVICE)
                .build()
                .map_err(trouble)?;
            let mut stream = MessageStream::for_match_rule(rule, conn, Some(QUEUED_SIGNALS))
                .await
                .map_err(trouble)?;
            while !events.is_closed() {
                match tokio::time::timeout(Duration::from_secs(3), stream.next()).await {
                    Ok(Some(_)) => {
                        let _ = events.try_send(());
                    }
                    Ok(None) => return Err(Trouble::Other("bus closed".into())),
                    Err(_) => {}
                }
            }
            Ok(())
        })
    }
}

impl Bus {
    async fn call_device(&self, method: &'static str, device_id: &str) -> Result<(), Trouble> {
        if !valid_fwupd_id(device_id) {
            return Err(Trouble::Other("refused invalid fwupd device ID".into()));
        }
        self.proxy()
            .await?
            .call_with_flags::<_, _, ()>(method, MethodFlags::ALLOW_INTERACTIVE_AUTH, &(device_id,))
            .await
            .map(|_| ())
            .map_err(trouble)
    }
}
