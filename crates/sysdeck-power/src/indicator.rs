//! What the power indicator of the bar shows and does, with the same reading and the same
//! commands as the panel: the profiles of `power-profiles-daemon`, the system profiles that
//! `sysdeck-powerd` applies, the savings and the ways to charge the battery. Whatever is
//! chosen is checked again against what is there right before it is done, so a choice never
//! lands on something other than what the user saw. Everything blocks, on a connection of its
//! own, so it is only called from a thread that can wait. Nothing here is privileged: polkit
//! is asked by the daemon or by `sysdeck-powerd`, and the password by the agent of the session.

use std::future::Future;

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::Connection;

use crate::model::{self, ChargeMode, Saving, SavingState, Snapshot, SystemProfile};
use crate::power::{Command, Power};

/// What the user saw of a choice, to be checked against what is there when they make it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
    /// A profile of the daemon, by its name, and whether it was the one in use.
    Daemon {
        name: String,
        on: bool,
    },
    System {
        profile: SystemProfile,
        on: bool,
    },
    /// A saving, and the state it was in: a switch that was half on is turned on.
    Saving {
        saving: Saving,
        state: SavingState,
    },
    Charge {
        mode: ChargeMode,
        on: bool,
    },
}

/// One thing the menu offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice<T> {
    pub what: T,
    /// It is the one in use (a profile, a way to charge) or it is on (a saving).
    pub on: bool,
    /// This machine takes it now: a laptop on its battery does not take full performance.
    pub enabled: bool,
    pub pin: Pin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// The profile of the daemon in use, by the daemon's name.
    pub active: String,
    /// The system profile in use, when its settings are exactly what is set.
    pub system_active: Option<SystemProfile>,
    /// The daemon holds the performance profile back.
    pub degraded: bool,
    pub profiles: Vec<Choice<String>>,
    pub system: Vec<Choice<SystemProfile>>,
    /// Only a laptop has them.
    pub savings: Vec<Choice<Saving>>,
    pub charge: Vec<Choice<ChargeMode>>,
}

/// What came of a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    Done,
    /// It is not what the user saw any more: nothing was done.
    Changed,
    Failed,
}

fn view_of(snapshot: &Snapshot) -> View {
    let mut profiles: Vec<_> = snapshot
        .profiles
        .iter()
        .map(|profile| {
            let on = profile.name == snapshot.active;
            Choice {
                what: profile.name.clone(),
                on,
                enabled: true,
                pin: Pin::Daemon {
                    name: profile.name.clone(),
                    on,
                },
            }
        })
        .collect();
    profiles.sort_by_key(|choice| model::order(&choice.what));
    let system = snapshot.system.as_ref();
    View {
        active: snapshot.active.clone(),
        system_active: system.and_then(|system| system.active),
        degraded: snapshot.degraded.is_some(),
        profiles,
        system: system.map_or_else(Vec::new, |system| {
            system
                .profiles
                .iter()
                .map(|(profile, why)| {
                    let on = system.active == Some(*profile);
                    Choice {
                        what: *profile,
                        on,
                        enabled: why.is_none(),
                        pin: Pin::System {
                            profile: *profile,
                            on,
                        },
                    }
                })
                .collect()
        }),
        savings: system.map_or_else(Vec::new, |system| {
            system
                .savings
                .iter()
                .map(|(saving, state)| Choice {
                    what: *saving,
                    on: *state == SavingState::On,
                    enabled: true,
                    pin: Pin::Saving {
                        saving: *saving,
                        state: *state,
                    },
                })
                .collect()
        }),
        charge: system
            .and_then(|system| system.charge.as_ref())
            .map_or_else(Vec::new, |charge| {
                charge
                    .modes
                    .iter()
                    .map(|mode| {
                        let on = charge.active == Some(*mode);
                        Choice {
                            what: *mode,
                            on,
                            enabled: true,
                            pin: Pin::Charge { mode: *mode, on },
                        }
                    })
                    .collect()
            }),
    }
}

/// What to run so that the choice `pin` stands for is made, or why not: it must still be
/// offered and as it was when the user saw it. Choosing what is in use does nothing.
fn plan(now: &Snapshot, pin: &Pin) -> Result<Command, Chosen> {
    let system = now.system.as_ref();
    match pin {
        Pin::Daemon { name, on } => {
            let there = now.profiles.iter().any(|profile| profile.name == *name);
            if !there || (now.active == *name) != *on {
                return Err(Chosen::Changed);
            }
            Ok(if *on {
                Command::Refresh
            } else {
                Command::Set(name.clone())
            })
        }
        Pin::System { profile, on } => {
            let system = system.ok_or(Chosen::Changed)?;
            let offered = system
                .profiles
                .iter()
                .any(|(one, why)| one == profile && why.is_none());
            if !offered || (system.active == Some(*profile)) != *on {
                return Err(Chosen::Changed);
            }
            Ok(if *on {
                Command::Refresh
            } else {
                Command::ApplySystem(*profile)
            })
        }
        Pin::Saving { saving, state } => {
            let system = system.ok_or(Chosen::Changed)?;
            let same = system
                .savings
                .iter()
                .any(|(one, now)| one == saving && now == state);
            if !same {
                return Err(Chosen::Changed);
            }
            Ok(Command::SetSaving {
                saving: *saving,
                on: *state != SavingState::On,
            })
        }
        Pin::Charge { mode, on } => {
            let charge = system
                .and_then(|system| system.charge.as_ref())
                .ok_or(Chosen::Changed)?;
            if !charge.modes.contains(mode) || (charge.active == Some(*mode)) != *on {
                return Err(Chosen::Changed);
            }
            Ok(if *on {
                Command::Refresh
            } else {
                Command::SetCharge(*mode)
            })
        }
    }
}

fn block<T>(work: impl Future<Output = T>) -> Option<T> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    Some(runtime.block_on(work))
}

async fn power() -> Option<Power> {
    Connection::system().await.ok().map(Power::new)
}

/// The profiles and what can be changed now; `None` when the daemon is not there.
pub fn read() -> Option<View> {
    block(async {
        let snapshot = power().await?.snapshot().await.ok()?;
        Some(view_of(&snapshot))
    })
    .flatten()
}

/// Sends `()` for each thing the daemon or UPower announces, until the receiver is gone or
/// the connection is lost.
pub fn follow(events: &mpsc::Sender<()>) {
    block(async {
        let mut changes = power().await?.changes().await.ok()?;
        while !events.is_closed() && changes.next().await.is_some() {
            // A full queue already has a reading coming.
            let _ = events.try_send(());
        }
        Some(())
    });
}

/// Makes the choice `pin` stands for, if it is still what the user saw.
pub fn choose(pin: &Pin) -> Chosen {
    block(async {
        let Some(power) = power().await else {
            return Chosen::Failed;
        };
        let Ok(now) = power.snapshot().await else {
            return Chosen::Failed;
        };
        match plan(&now, pin) {
            Ok(command) if power.run(&command).await.is_ok() => Chosen::Done,
            Ok(_) => Chosen::Failed,
            Err(why) => why,
        }
    })
    .unwrap_or(Chosen::Failed)
}

#[cfg(test)]
mod tests;
