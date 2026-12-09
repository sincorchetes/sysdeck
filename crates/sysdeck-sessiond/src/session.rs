//! The conversation with logind and UPower (system bus) and the user's systemd (session bus).

use std::time::Duration;

use futures_util::StreamExt;
use sysdeck_core::session_power::{Action, IdleThen, SessionPower, Supply};
use zbus::{Connection, OwnedFd, OwnedObjectPath, Proxy, proxy::CacheProperties};

use crate::{
    idle::Idle,
    notify::{self, Urgency},
    watch::{Reading, Watch},
};

const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const BATTERY_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const SYSTEMD_MANAGER: &str = "org.freedesktop.systemd1.Manager";

/// The user unit that locks the screen; it is ready once the screen is locked.
pub const LOCK_UNIT: &str = "sysdeck-lock.service";
/// Less than the 5 seconds logind waits for a delay lock by default.
const LOCK_PATIENCE: Duration = Duration::from_secs(4);
/// How often to look again even if nothing was announced: the battery and the choices.
const LOOK_EVERY: Duration = Duration::from_secs(10);

pub struct Session {
    system: Connection,
    user: Connection,
    watch: Watch,
    lid_lock: Option<OwnedFd>,
    sleep_lock: Option<OwnedFd>,
}

impl Session {
    pub fn new(system: Connection, user: Connection) -> Self {
        Self {
            system,
            user,
            watch: Watch::default(),
            lid_lock: None,
            sleep_lock: None,
        }
    }

    pub fn holds_lid(&self) -> bool {
        self.lid_lock.is_some()
    }

    pub fn delays_sleep(&self) -> bool {
        self.sleep_lock.is_some()
    }

    /// Looks at the machine and does what the choices say about what changed.
    /// Returns where the power comes from, which decides the choices that apply.
    pub async fn look(&mut self, power: &SessionPower) -> zbus::Result<Supply> {
        let reading = self.reading().await?;
        let orders = self.watch.read(power, reading);
        if !orders.hold_lid {
            self.lid_lock = None;
        } else if self.lid_lock.is_none() {
            self.lid_lock = Some(self.inhibit("handle-lid-switch", "block").await?);
        }
        if let Some(percent) = orders.low_battery
            && let Some(action) = orders.act
        {
            let notice = notify::low_battery(percent, action);
            notify::show(&self.user, notice, Urgency::Critical).await;
        }
        if let Some(action) = orders.act {
            self.act_and_tell(action).await?;
        }
        Ok(reading.supply)
    }

    /// Does `action`, and tells the user if it could not be done.
    async fn act_and_tell(&self, action: Action) -> zbus::Result<()> {
        let done = self.act(action).await;
        if let Err(error) = &done {
            let notice = notify::action_failed(action, &error.to_string());
            notify::show(&self.user, notice, Urgency::Normal).await;
        }
        done
    }

    /// The machine has been idle long enough for this.
    pub async fn idled(&self, then: IdleThen) -> zbus::Result<()> {
        match then {
            IdleThen::Lock => self.lock().await,
            IdleThen::Do(action) => self.act_and_tell(action).await,
        }
    }
    /// Asks to be waited for before the machine sleeps, to lock the screen first.
    pub async fn delay_sleep(&mut self) -> zbus::Result<()> {
        self.sleep_lock = Some(self.inhibit("sleep", "delay").await?);
        Ok(())
    }

    /// The machine is about to sleep (`true`) or has woken up.
    pub async fn sleeping(&mut self, about_to: bool) -> zbus::Result<()> {
        if !about_to {
            return self.delay_sleep().await;
        }
        let locked = self.lock().await;
        if let Err(error) = &locked {
            let notice = notify::lock_failed(&error.to_string());
            notify::show(&self.user, notice, Urgency::Normal).await;
        }
        // Let it sleep whether or not the screen locked: a closed laptop must not stay awake.
        self.sleep_lock = None;
        locked
    }

    /// Follows the machine until the buses go away. Without `idle` nothing is done about
    /// idleness; the lid, the battery and sleeping are still followed.
    pub async fn run(
        &mut self,
        choices: impl Fn() -> SessionPower,
        mut idle: Option<Idle>,
    ) -> zbus::Result<()> {
        let logind = login(&self.system).await?;
        let mut sleeps = logind.receive_signal("PrepareForSleep").await?;
        let changes = proxy(
            &self.system,
            UPOWER,
            UPOWER_PATH,
            "org.freedesktop.DBus.Properties",
        )
        .await?;
        let mut changes = changes.receive_signal("PropertiesChanged").await?;
        report(self.delay_sleep().await);
        let mut tick = tokio::time::interval(LOOK_EVERY);
        loop {
            tokio::select! {
                _ = tick.tick() => self.look_and_plan(&choices(), &mut idle).await,
                Some(_) = changes.next() => self.look_and_plan(&choices(), &mut idle).await,
                Some(signal) = sleeps.next() => {
                    let about_to = signal.body().deserialize()?;
                    report(self.sleeping(about_to).await);
                }
                due = next_due(&mut idle) => match due {
                    Some(then) => report(self.idled(then).await),
                    None => {
                        eprintln!("sysdeck-sessiond: idleness is no longer followed");
                        idle = None;
                    }
                },
                else => return Ok(()),
            }
        }
    }

    async fn look_and_plan(&mut self, power: &SessionPower, idle: &mut Option<Idle>) {
        match self.look(power).await {
            Ok(supply) => {
                if let Some(idle) = idle
                    && let Err(error) = idle.follow(power.on(supply).idle_steps())
                {
                    eprintln!("sysdeck-sessiond: {error}");
                }
            }
            Err(error) => report(Err(error)),
        }
    }

    async fn reading(&self) -> zbus::Result<Reading> {
        let upower = proxy(&self.system, UPOWER, UPOWER_PATH, UPOWER).await?;
        let battery = proxy(&self.system, UPOWER, BATTERY_PATH, DEVICE).await?;
        let on_battery: bool = upower.get_property("OnBattery").await?;
        let charge = if battery.get_property("IsPresent").await? {
            let percent: f64 = battery.get_property("Percentage").await?;
            // Bounded first, so the conversion cannot lose anything that matters.
            Some(percent.clamp(0.0, 100.0).ceil() as u8)
        } else {
            None
        };
        Ok(Reading {
            supply: if on_battery {
                Supply::Battery
            } else {
                Supply::Mains
            },
            lid_closed: upower.get_property("LidIsClosed").await?,
            docked: login(&self.system).await?.get_property("Docked").await?,
            charge,
        })
    }

    async fn inhibit(&self, what: &str, mode: &str) -> zbus::Result<OwnedFd> {
        let why = "sysdeck does what you chose for it";
        login(&self.system)
            .await?
            .call("Inhibit", &(what, "sysdeck", why, mode))
            .await
    }

    /// Does `action`, only if logind says it can be done without asking anyone.
    async fn act(&self, action: Action) -> zbus::Result<()> {
        let (can, run) = match action {
            Action::Nothing => return Ok(()),
            Action::Suspend => ("CanSuspend", "Suspend"),
            Action::Hibernate => ("CanHibernate", "Hibernate"),
            Action::PowerOff => ("CanPowerOff", "PowerOff"),
        };
        let logind = login(&self.system).await?;
        let answer: String = logind.call(can, &()).await?;
        if answer != "yes" {
            return Err(zbus::Error::Failure(format!(
                "{can} says {answer:.20}, so nothing is done"
            )));
        }
        logind.call(run, &(false,)).await
    }

    /// Starts the lock unit and waits until systemd says how it went.
    async fn lock(&self) -> zbus::Result<()> {
        let systemd = proxy(&self.user, SYSTEMD, SYSTEMD_PATH, SYSTEMD_MANAGER).await?;
        // Without a subscription systemd announces nothing; a second one is refused.
        let _ = systemd.call_method("Subscribe", &()).await;
        let mut removed = systemd.receive_signal("JobRemoved").await?;
        let job: OwnedObjectPath = systemd.call("StartUnit", &(LOCK_UNIT, "replace")).await?;
        let finished = async {
            while let Some(signal) = removed.next().await {
                let (_, path, _, result): (u32, OwnedObjectPath, String, String) =
                    signal.body().deserialize()?;
                if path == job {
                    return match result.as_str() {
                        "done" => Ok(()),
                        _ => Err(zbus::Error::Failure(format!("locking: {result:.20}"))),
                    };
                }
            }
            Err(zbus::Error::Failure("locking: no answer".to_owned()))
        };
        tokio::time::timeout(LOCK_PATIENCE, finished)
            .await
            .unwrap_or_else(|_| Err(zbus::Error::Failure("locking took too long".to_owned())))
    }
}

/// What is due next; never ready when idleness is not followed.
async fn next_due(idle: &mut Option<Idle>) -> Option<IdleThen> {
    match idle {
        Some(idle) => idle.due().await,
        None => std::future::pending().await,
    }
}

/// A failure is written to the journal and the service goes on.
fn report(result: zbus::Result<()>) {
    if let Err(error) = result {
        eprintln!("sysdeck-sessiond: {error}");
    }
}

async fn login(system: &Connection) -> zbus::Result<Proxy<'static>> {
    proxy(system, LOGIN, LOGIN_PATH, LOGIN_MANAGER).await
}

/// A proxy that asks every time: a cached answer could be the one from before the change.
async fn proxy(
    connection: &Connection,
    destination: &'static str,
    path: &'static str,
    interface: &'static str,
) -> zbus::Result<Proxy<'static>> {
    zbus::proxy::Builder::new(connection)
        .destination(destination)
        .path(path)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

#[cfg(test)]
mod tests;
