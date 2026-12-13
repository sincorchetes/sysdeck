//! The loop of the service: what it waits for and what it does when each thing happens.

use futures_util::StreamExt;
use sysdeck_core::session_power::SessionPower;
use tokio::sync::watch;

use super::{LOOK_EVERY, Session, UPOWER, UPOWER_PATH, login, proxy};
use crate::idle::{Heard, Idle};

impl Session {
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
        let mut holds = self.holds.take();
        let mut held = holds.as_ref().is_some_and(|holds| *holds.borrow());
        loop {
            tokio::select! {
                _ = tick.tick() => self.look_and_plan(&choices(), &mut idle, held).await,
                Some(_) = changes.next() => self.look_and_plan(&choices(), &mut idle, held).await,
                asked = next_hold(&mut holds) => {
                    held = asked.unwrap_or(false);
                    if asked.is_none() {
                        holds = None;
                    }
                    // The light comes back at once; the wait starts again when it is let go.
                    if held {
                        report(self.woke().await);
                    }
                    self.look_and_plan(&choices(), &mut idle, held).await;
                }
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

    /// With `held`, nothing is waited for: a program asks for the screen to be left as it is.
    async fn look_and_plan(&mut self, power: &SessionPower, idle: &mut Option<Idle>, held: bool) {
        match self.look(power).await {
            Ok(supply) => {
                let plan = if held {
                    Vec::new()
                } else {
                    power.on(supply).idle_steps()
                };
                if let Some(idle) = idle
                    && let Err(error) = idle.follow(plan)
                {
                    eprintln!("sysdeck-sessiond: {error}");
                }
            }
            Err(error) => report(Err(error)),
        }
    }
}

/// What is due next; never ready when idleness is not followed.
async fn next_due(idle: &mut Option<Idle>) -> Option<Heard> {
    match idle {
        Some(idle) => idle.due().await,
        None => std::future::pending().await,
    }
}

/// Whether programs ask for the screen to be left as it is, when that changes; never ready
/// without the service, and `None` once it is gone.
async fn next_hold(holds: &mut Option<watch::Receiver<bool>>) -> Option<bool> {
    match holds {
        Some(holds) => holds
            .changed()
            .await
            .ok()
            .map(|()| *holds.borrow_and_update()),
        None => std::future::pending().await,
    }
}

/// A failure is written to the journal and the service goes on.
fn report(result: zbus::Result<()>) {
    if let Err(error) = result {
        eprintln!("sysdeck-sessiond: {error}");
    }
}
