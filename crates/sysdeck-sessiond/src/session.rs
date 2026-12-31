//! The conversation with logind and UPower (system bus) and the user's systemd (session bus).

use std::time::Duration;

use sysdeck_core::session_power::{Action, IdleThen, SessionPower, Supply};
use tokio::sync::watch;
use zbus::{Connection, OwnedFd};

use crate::{
    notify::{self, Urgency},
    watch::{Orders, Reading, Watch},
};

mod bus;
mod dimming;
mod follow;
mod locking;
use bus::{flag, login, properties, proxy};
pub use dimming::Dimmer;
pub use locking::Locker;

const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const BATTERY_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE: &str = "org.freedesktop.UPower.Device";

/// How often the choices are looked at, so a choice made in the panel applies within this. The
/// machine is looked at again only when they changed, or when UPower says it did.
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
    /// Whether a program asks for the screen to be left as it is (a game, a video).
    holds: Option<watch::Receiver<bool>>,
    /// How often the choices are looked at: [`LOOK_EVERY`], shorter in the tests.
    look_every: Duration,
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
            holds: None,
            look_every: LOOK_EVERY,
        }
    }

    /// Leaves the screen alone while programs ask for it, as told by `saver::serve`.
    pub fn holding_with(self, holds: watch::Receiver<bool>) -> Self {
        Self {
            holds: Some(holds),
            ..self
        }
    }

    /// Dims the backlights found in this folder instead of those of the machine.
    pub fn dimming_with(self, dimmer: Dimmer) -> Self {
        Self { dimmer, ..self }
    }

    pub fn is_dimmed(&self) -> bool {
        self.dimmer.is_dimmed()
    }

    /// Looks at the choices this often instead of every [`LOOK_EVERY`].
    pub fn looking_every(self, look_every: Duration) -> Self {
        Self { look_every, ..self }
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
        let reading = self.reading(power).await?;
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
        if !self.still_holds(&orders, power).await? {
            return Ok(reading.supply);
        }
        if let Some(percent) = orders.low_battery
            && let Some(action) = orders.act
        {
            let notice = notify::low_battery(percent, action);
            notify::show(&self.user, notice, Urgency::Critical).await;
        }
        if let Some(action) = orders.act
            && self.still_holds(&orders, power).await?
        {
            self.act_and_tell(action).await?;
        }
        Ok(reading.supply)
    }

    /// Looks at the machine again, right before acting: the reason for the order may be gone.
    async fn still_holds(&self, orders: &Orders, power: &SessionPower) -> zbus::Result<bool> {
        if orders.act.is_none() {
            return Ok(true);
        }
        Ok(orders.still_holds(&self.reading(power).await?))
    }

    /// The power button was pressed: does what was chosen for the supply in use. With nothing
    /// chosen, logind was not held back and has already done what it does.
    pub async fn power_button_pressed(&self, power: &SessionPower) -> zbus::Result<()> {
        let reading = self.reading(power).await?;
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

    /// Each thing asked is a wake-up of this service, so the fewest are: the charge is only
    /// read when something is to be done when the battery runs low.
    async fn reading(&self, power: &SessionPower) -> zbus::Result<Reading> {
        let upower = properties(&self.system, UPOWER, UPOWER_PATH, UPOWER).await?;
        let charge = if power.low_battery.is_some() {
            self.charge().await?
        } else {
            None
        };
        Ok(Reading {
            supply: if flag(&upower, "OnBattery")? {
                Supply::Battery
            } else {
                Supply::Mains
            },
            lid_closed: flag(&upower, "LidIsClosed")?,
            docked: login(&self.system).await?.get_property("Docked").await?,
            charge,
        })
    }

    /// The charge of the battery in percent; `None` with no battery.
    async fn charge(&self) -> zbus::Result<Option<u8>> {
        let battery = properties(&self.system, UPOWER, BATTERY_PATH, DEVICE).await?;
        if !flag(&battery, "IsPresent")? {
            return Ok(None);
        }
        let percent = battery
            .get("Percentage")
            .map(f64::try_from)
            .transpose()?
            .unwrap_or_default();
        // Bounded first, so the conversion cannot lose anything that matters.
        Ok(Some(percent.clamp(0.0, 100.0).ceil() as u8))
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

#[cfg(test)]
mod tests;
