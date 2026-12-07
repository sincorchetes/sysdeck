//! Unified peripheral backend combining `/sys/bus/usb/devices` (read-only), `org.usbguard1`
//! (system bus), and `org.freedesktop.bolt` (system bus).
//!
//! Background reads never set `ALLOW_INTERACTIVE_AUTH` (a poll never prompts). User actions set
//! `ALLOW_INTERACTIVE_AUTH` and re-verify pinned device identities against fresh D-Bus state.

use std::{
    num::NonZeroUsize,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use futures_util::{StreamExt, future::BoxFuture};
use tokio::sync::{OnceCell, mpsc};
use zbus::{Connection, MatchRule, MessageStream, Proxy, message::Type, proxy::MethodFlags};

use super::{
    Action, Peripherals, Trouble,
    bolt::{self, BOLT_ROOT, is_auth_denied, is_missing, map_err},
};
use crate::{
    model::{
        BoltState, GuardTarget, MAX_USB, Snapshot, UsbGuardState, clean,
        rule::{GuardEntry, merge_guard, parse_guard_entry},
    },
    safety::UsbGuardPin,
    sysfs::read_usb,
};

pub(super) const GUARD_SERVICE: &str = "org.usbguard1";
pub(super) const GUARD_DEVICES_PATH: &str = "/org/usbguard1/Devices";
const IF_GUARD_DEVICES: &str = "org.usbguard.Devices1";
const GUARD_ROOT: &str = "/org/usbguard1";

const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

pub struct Bus {
    connection: OnceCell<Connection>,
    sysfs_root: PathBuf,
    /// True once the user deliberately unlocked USBGuard listing for this session; reset if
    /// authorization lapses.
    guard_unlocked: AtomicBool,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            connection: OnceCell::new(),
            sysfs_root: "/sys".into(),
            guard_unlocked: AtomicBool::new(false),
        }
    }
}

impl Bus {
    #[cfg(test)]
    pub fn over(connection: Connection, sysfs_root: PathBuf) -> Self {
        let cell = OnceCell::new();
        let _ = cell.set(connection);
        Self {
            connection: cell,
            sysfs_root,
            guard_unlocked: AtomicBool::new(false),
        }
    }

    async fn connect(&self) -> Result<&Connection, Trouble> {
        self.connection
            .get_or_try_init(Connection::system)
            .await
            .map_err(|e| Trouble::Other(clean(&e.to_string())))
    }

    async fn list_guard(
        &self,
        conn: &Connection,
        interactive: bool,
    ) -> Result<(UsbGuardState, Vec<GuardEntry>), Trouble> {
        let proxy =
            match Proxy::new(conn, GUARD_SERVICE, GUARD_DEVICES_PATH, IF_GUARD_DEVICES).await {
                Ok(p) => p,
                Err(e) if is_missing(&e) => return Ok((UsbGuardState::Absent, Vec::new())),
                Err(e) => return Err(map_err(e)),
            };
        let flags = if interactive {
            MethodFlags::ALLOW_INTERACTIVE_AUTH
        } else {
            MethodFlags::empty()
        };
        let raw: Result<Option<Vec<(u32, String)>>, zbus::Error> = proxy
            .call_with_flags("listDevices", flags, &("match",))
            .await;
        match raw {
            Ok(list) => {
                self.guard_unlocked.store(true, Ordering::Relaxed);
                let entries = list
                    .unwrap_or_default()
                    .into_iter()
                    .take(MAX_USB)
                    .filter_map(|(id, rule)| parse_guard_entry(id, &rule))
                    .collect();
                Ok((UsbGuardState::Active, entries))
            }
            Err(e) if is_missing(&e) => Ok((UsbGuardState::Absent, Vec::new())),
            Err(e) if !interactive && is_auth_denied(&e) => {
                self.guard_unlocked.store(false, Ordering::Relaxed);
                Ok((UsbGuardState::Locked, Vec::new()))
            }
            Err(e) => Err(map_err(e)),
        }
    }

    async fn apply_usb_policy(
        &self,
        conn: &Connection,
        pin: &UsbGuardPin,
        target: GuardTarget,
        permanent: bool,
    ) -> Result<(), Trouble> {
        let (state, entries) = self.list_guard(conn, true).await?;
        if state != UsbGuardState::Active {
            return Err(Trouble::Other(
                "USBGuard is not active on the system bus".into(),
            ));
        }
        let live = entries
            .iter()
            .find(|e| e.id == pin.guard_id)
            .ok_or_else(|| Trouble::Other("USB device disappeared before confirmation".into()))?;
        if !pin.matches_entry(live) {
            return Err(Trouble::Other(
                "USBGuard device ID shifted before confirmation; aborted".into(),
            ));
        }
        let proxy = Proxy::new(conn, GUARD_SERVICE, GUARD_DEVICES_PATH, IF_GUARD_DEVICES)
            .await
            .map_err(map_err)?;
        proxy
            .call_with_flags::<_, _, u32>(
                "applyDevicePolicy",
                MethodFlags::ALLOW_INTERACTIVE_AUTH,
                &(pin.guard_id, target.code(), permanent),
            )
            .await
            .map(|_| ())
            .map_err(map_err)
    }
}

impl Peripherals for Bus {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(async move {
            let root = self.sysfs_root.clone();
            let sys_usb = tokio::task::spawn_blocking(move || read_usb(&root))
                .await
                .map_err(|e| Trouble::Other(clean(&e.to_string())))?;

            let Ok(conn) = self.connect().await else {
                return Ok(Snapshot {
                    usb: sys_usb,
                    usbguard: UsbGuardState::Absent,
                    bolt: BoltState::Absent,
                });
            };
            // Never set `interactive = true` during periodic reads!
            let (usbguard, entries) = self
                .list_guard(conn, false)
                .await
                .unwrap_or((UsbGuardState::Absent, Vec::new()));
            let usb = if usbguard == UsbGuardState::Active {
                merge_guard(sys_usb, entries)
            } else {
                sys_usb
            };
            let bolt = bolt::read_bolt(conn).await.unwrap_or(BoltState::Absent);
            Ok(Snapshot {
                usb,
                usbguard,
                bolt,
            })
        })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            let conn = self.connect().await?;
            match action {
                Action::UnlockGuard => self.list_guard(conn, true).await.map(|_| ()),
                Action::UsbPolicy {
                    pin,
                    target,
                    permanent,
                } => self.apply_usb_policy(conn, &pin, target, permanent).await,
                Action::BoltAuthorize { pin } => bolt::authorize(conn, &pin).await,
                Action::BoltEnroll { pin } => bolt::enroll(conn, &pin).await,
                Action::BoltForget { pin } => bolt::forget(conn, &pin).await,
            }
        })
    }

    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            let conn = self.connect().await?;
            let guard_rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .path_namespace(GUARD_ROOT)
                .build()
                .map_err(map_err)?;
            let bolt_rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .path_namespace(BOLT_ROOT)
                .build()
                .map_err(map_err)?;
            let mut s1 = MessageStream::for_match_rule(guard_rule, conn, Some(QUEUED_SIGNALS))
                .await
                .map_err(map_err)?;
            let mut s2 = MessageStream::for_match_rule(bolt_rule, conn, Some(QUEUED_SIGNALS))
                .await
                .map_err(map_err)?;
            while !events.is_closed() {
                tokio::select! {
                    msg = s1.next() => {
                        match msg {
                            Some(_) => { let _ = events.try_send(()); }
                            None => return Err(Trouble::Other("bus closed".into())),
                        }
                    }
                    msg = s2.next() => {
                        match msg {
                            Some(_) => { let _ = events.try_send(()); }
                            None => return Err(Trouble::Other("bus closed".into())),
                        }
                    }
                    () = tokio::time::sleep(Duration::from_secs(3)) => {}
                }
            }
            Ok(())
        })
    }
}
