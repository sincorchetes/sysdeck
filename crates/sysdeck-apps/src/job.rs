//! Background job of the Apps panel: polls `app-sysdeck-*.service` session units and executes
//! `StartTransientUnit`, `StopUnit`, `ResetFailedUnit`, and `config.toml` updates.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::{
    sync::mpsc,
    time::{MissedTickBehavior, interval},
};

use crate::{
    ID,
    backend::{Action, Apps, Outcome, Trouble},
    model::Snapshot,
};

const POLL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Refresh,
    Act(Action),
}

#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Trouble>),
    Done(Result<Outcome, Trouble>),
}

pub fn job(apps: Arc<dyn Apps>, requests: mpsc::Receiver<Request>) -> Job {
    Job::new(ID, move |outbox| run(apps, requests, outbox, POLL))
}

pub async fn run(
    apps: Arc<dyn Apps>,
    mut requests: mpsc::Receiver<Request>,
    outbox: Outbox,
    poll: Duration,
) {
    if !outbox.send(Message::Snapshot(apps.read().await)).await {
        return;
    }
    let mut tick = interval(poll);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    tick.tick().await;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if !outbox.send(Message::Snapshot(apps.read().await)).await {
                    return;
                }
            }
            req = requests.recv() => {
                let Some(req) = req else {
                    return;
                };
                match req {
                    Request::Refresh => {
                        if !outbox.send(Message::Snapshot(apps.read().await)).await {
                            return;
                        }
                    }
                    Request::Act(action) => {
                        let res = apps.act(action).await;
                        let ok = res.is_ok();
                        if !outbox.send(Message::Done(res)).await {
                            return;
                        }
                        if ok && !outbox.send(Message::Snapshot(apps.read().await)).await {
                            return;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    use std::sync::Mutex;

    use futures_util::future::BoxFuture;

    use super::*;

    #[derive(Default)]
    pub struct Fake {
        pub snapshot: Mutex<Snapshot>,
        pub actions: Mutex<Vec<Action>>,
    }

    impl Apps for Fake {
        fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
            let snap = self.snapshot.lock().unwrap().clone();
            Box::pin(async move { Ok(snap) })
        }

        fn act(&self, action: Action) -> BoxFuture<'_, Result<Outcome, Trouble>> {
            self.actions.lock().unwrap().push(action.clone());
            let out = match action {
                Action::LaunchTransient { name, .. } => Outcome::Launched(format!(
                    "app-sysdeck-{}-1.service",
                    name.to_ascii_lowercase()
                )),
                Action::TogglePin { name, .. } => Outcome::Pinned { name, on: true },
                _ => Outcome::Done,
            };
            Box::pin(async move { Ok(out) })
        }
    }
}

#[cfg(test)]
mod tests;
