//! The conversation with logind and UPower (system bus) and the user's systemd (session bus).

use std::time::Duration;

use futures_util::StreamExt;
use sysdeck_core::session_power::{Action, IdleThen, SessionPower, Supply};
use zbus::{Connection, OwnedFd};

use crate::{
    idle::{Heard, Idle},
    notify::{self, Urgency},
    watch::{Reading, Watch},
};

mod bus;
mod dimming;
mod locking;
use bus::{login, proxy};
pub use dimming::Dimmer;
pub use locking::Locker;

const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const BATTERY_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE: &str = "org.freedesktop.UPower.Device";

/// How often to look again even if nothing was announced: the battery and the choices.
const LOOK_EVERY: Duration = Duration::from_secs(10);

pub struct Session {
    system: Connection,
    user: Connection,
    watch: Watch,
    lid_lock: Option<OwnedFd>,
    power_key_lock: Option<OwnedFd>,
    sleep_lock: Option<OwnedFd>,
    locker: Locker,
    dimmer: Dimmer,
}

impl Session {
    pub fn new(system: Connection, user: Connection) -> Self {
        Self {
            system,
            user,
            watch: Watch::default(),
            lid_lock: None,
            power_key_lock: None,
            sleep_lock: None,
            locker: Locker::default(),
            dimmer: Dimmer::default(),
        }
    }

    /// Dims the backlights found in this folder instead of those of the machine.
    pub fn dimming_with(self, dimmer: Dimmer) -> Self {
        Self { dimmer, ..self }
    }

    pub fn is_dimmed(&self) -> bool {
        self.dimmer.is_dimmed()
    }

    pub fn locking_with(self, locker: Locker) -> Self {
        Self { locker, ..self }
    }

    pub fn holds_lid(&self) -> bool {
        self.lid_lock.is_some()
    }

    pub fn holds_power_key(&self) -> bool {
        self.power_key_lock.is_some()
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
        if !orders.hold_power_key {
            self.power_key_lock = None;
        } else if self.power_key_lock.is_none() {
            self.power_key_lock = Some(self.inhibit("handle-power-key", "block").await?);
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

    /// The power button was pressed: does what was chosen for the supply in use. With nothing
    /// chosen, logind was not held back and has already done what it does.
    pub async fn power_button_pressed(&self, power: &SessionPower) -> zbus::Result<()> {
        let reading = self.reading().await?;
        match power.on(reading.supply).power_button_action() {
            Some(action) => self.act_and_tell(action).await,
            None => Ok(()),
        }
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
    pub async fn idled(&mut self, then: IdleThen) -> zbus::Result<()> {
        match then {
            IdleThen::Dim => self.dimmer.dim(&self.system).await,
            IdleThen::Lock => self.lock().await,
            IdleThen::Do(action) => self.act_and_tell(action).await,
        }
    }
    /// Somebody is back: the screen gets its light again.
    pub async fn woke(&mut self) -> zbus::Result<()> {
        self.dimmer.restore(&self.system).await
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
                    Some(Heard::Due(then)) => report(self.idled(then).await),
                    Some(Heard::Active) => report(self.woke().await),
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

    async fn lock(&self) -> zbus::Result<()> {
        self.locker.lock(&self.system).await
    }
}

/// What is due next; never ready when idleness is not followed.
async fn next_due(idle: &mut Option<Idle>) -> Option<Heard> {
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

#[cfg(test)]
mod tests;
