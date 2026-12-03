//! The job that keeps the panel up to date and does what it is asked.
//!
//! The lights are read from `/sys` on a blocking task, a few small files; a change is asked of
//! `systemd-logind` on its own task, as polkit may take a while to answer.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use sysdeck_panel::{Job, Outbox};
use tokio::{sync::mpsc, task};
use zbus::Connection;

use crate::{
    ID,
    bus::{Command, Logind},
    model::Device,
    read,
};

/// How often the lights are read: the keys of the machine change them behind our back.
pub const REFRESH: Duration = Duration::from_secs(3);
/// How long after a change they are read again, for the kernel to have it.
pub const AFTER_COMMAND: Duration = Duration::from_millis(200);

/// What the job tells the panel.
#[derive(Debug)]
pub enum Message {
    Devices(Vec<Device>),
    /// A command finished: `Ok`, or the reason it did not work.
    Done(Result<(), String>),
    /// There is no session bus or system bus to talk to.
    Unavailable(String),
}

/// The job, to be started once. It ends when the panel (the sender) or the UI is gone.
pub fn job(commands: mpsc::Receiver<Command>) -> Job {
    Job::new(ID, move |out| async move {
        match Connection::system().await {
            Ok(connection) => {
                watch("/".into(), Logind::new(connection), commands, out, REFRESH).await;
            }
            Err(e) => {
                out.send(Message::Unavailable(e.to_string())).await;
            }
        }
    })
}

async fn read_lights(root: &Path) -> Option<Vec<Device>> {
    let here = root.to_path_buf();
    task::spawn_blocking(move || read::read(&here)).await.ok()
}

/// Reports the lights now and every `refresh`, and carries out the commands as they come.
pub async fn watch(
    root: PathBuf,
    logind: Logind,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    refresh: Duration,
) {
    let (done, mut finished) = mpsc::channel::<()>(8);
    loop {
        let Some(lights) = read_lights(&root).await else {
            return;
        };
        if !out.send(Message::Devices(lights.clone())).await {
            return;
        }
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else { return };
                if command.rereads() {
                    tokio::spawn(act(logind.clone(), command, lights.clone(), out.clone(), done.clone()));
                }
            }
            Some(()) = finished.recv() => tokio::time::sleep(AFTER_COMMAND).await,
            () = tokio::time::sleep(refresh) => {}
        }
    }
}

async fn act(
    logind: Logind,
    command: Command,
    lights: Vec<Device>,
    out: Outbox,
    done: mpsc::Sender<()>,
) {
    let result = logind.run(&command, &lights).await;
    let ok = result.is_ok();
    out.send(Message::Done(result)).await;
    if ok {
        let _ = done.send(()).await;
    }
}

#[cfg(test)]
mod tests;
