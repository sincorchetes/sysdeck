//! Background task driving Podman / Docker socket reads, lifecycle requests, and log fetches.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::{
    sync::mpsc,
    time::{MissedTickBehavior, interval},
};

use crate::{
    ID,
    backend::{Action, Containers, Trouble},
    model::Snapshot,
};

const POLL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Refresh,
    Act(Action),
    Logs { id: String, name: String },
}

#[derive(Debug)]
pub enum Message {
    Snapshot(Result<Snapshot, Trouble>),
    Done(Result<(), Trouble>),
    Logs {
        name: String,
        result: Result<Vec<String>, Trouble>,
    },
}

pub fn job(containers: Arc<dyn Containers>, requests: mpsc::Receiver<Request>) -> Job {
    Job::new(ID, move |outbox| run(containers, requests, outbox, POLL))
}

pub async fn run(
    containers: Arc<dyn Containers>,
    mut requests: mpsc::Receiver<Request>,
    outbox: Outbox,
    poll: Duration,
) {
    if !outbox
        .send(Message::Snapshot(containers.read().await))
        .await
    {
        return;
    }
    let mut tick = interval(poll);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    tick.tick().await;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if !outbox.send(Message::Snapshot(containers.read().await)).await {
                    return;
                }
            }
            req = requests.recv() => {
                let Some(req) = req else {
                    return;
                };
                match req {
                    Request::Refresh => {
                        if !outbox.send(Message::Snapshot(containers.read().await)).await {
                            return;
                        }
                    }
                    Request::Act(action) => {
                        let res = containers.act(action).await;
                        let ok = res.is_ok();
                        if !outbox.send(Message::Done(res)).await {
                            return;
                        }
                        if ok && !outbox.send(Message::Snapshot(containers.read().await)).await {
                            return;
                        }
                    }
                    Request::Logs { id, name } => {
                        let result = containers.logs(id, name.clone()).await;
                        if !outbox.send(Message::Logs { name, result }).await {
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
    use std::{path::PathBuf, sync::Mutex};

    use futures_util::future::BoxFuture;

    use super::*;
    use crate::model::{EngineEndpoint, EngineInfo, EngineKind};

    pub struct Fake {
        pub snapshot: Mutex<Snapshot>,
        pub actions: Mutex<Vec<Action>>,
        pub log_lines: Vec<String>,
    }

    impl Default for Fake {
        fn default() -> Self {
            let ep = EngineEndpoint {
                kind: EngineKind::Podman,
                socket: PathBuf::from("/run/user/1000/podman/podman.sock"),
                rootless_path: true,
            };
            Self {
                snapshot: Mutex::new(Snapshot {
                    engines: vec![ep.clone()],
                    active: 0,
                    info: EngineInfo {
                        endpoint: ep,
                        version: "5.3.1".into(),
                        daemon_rootless: true,
                        selinux: false,
                    },
                    containers: vec![],
                    images: vec![],
                }),
                actions: Mutex::new(Vec::new()),
                log_lines: vec!["line 1".into(), "line 2".into()],
            }
        }
    }

    impl Containers for Fake {
        fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
            let snap = self.snapshot.lock().unwrap().clone();
            Box::pin(async move { Ok(snap) })
        }

        fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
            self.actions.lock().unwrap().push(action);
            Box::pin(async { Ok(()) })
        }

        fn logs(&self, _id: String, _name: String) -> BoxFuture<'_, Result<Vec<String>, Trouble>> {
            let lines = self.log_lines.clone();
            Box::pin(async move { Ok(lines) })
        }
    }
}

#[cfg(test)]
mod tests;
