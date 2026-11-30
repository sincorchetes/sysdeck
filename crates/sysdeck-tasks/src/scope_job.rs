//! The job that reads the processes, for the user alone or for the whole machine.
//!
//! The user's own processes are read from `/proc` every few seconds. When the panel asks
//! for every process (a key press, so the only read that may open a password prompt),
//! they come from `sysdeckd` instead. If that stops working, for example because the
//! authorization lapsed, the job goes back to the user's own processes and says why.

use std::{future::Future, time::Duration};

use sysdeck_core::{
    daemon::fetch_processes,
    host::process::{ProcessSampler, ProcessSnapshot, ProcessSource},
};
use sysdeck_panel::Outbox;
use tokio::{sync::mpsc, time::sleep};
use zbus::Connection;

use crate::{
    Message,
    scope::{Command, Scope, ScopeNote, ScopeReport, note_of},
};

/// Where the processes of the whole machine come from.
pub trait Machine: Send {
    /// With `interactive` polkit may ask the user for a password; a poll passes `false`.
    fn processes(
        &mut self,
        interactive: bool,
    ) -> impl Future<Output = Result<ProcessSnapshot, ScopeNote>> + Send;
}

/// The machine's processes from `sysdeckd`, over the system bus.
#[derive(Default)]
pub struct DbusMachine {
    /// Opened on the first use, so a panel nobody asks `a` of never touches the bus.
    connection: Option<Connection>,
}

impl DbusMachine {
    /// A machine that talks over `connection`, which `sysdeckd` must be reachable from.
    pub fn over(connection: Connection) -> Self {
        Self {
            connection: Some(connection),
        }
    }
}

impl Machine for DbusMachine {
    async fn processes(&mut self, interactive: bool) -> Result<ProcessSnapshot, ScopeNote> {
        let connection = match &mut self.connection {
            Some(connection) => connection,
            none => {
                let opened = Connection::system()
                    .await
                    .map_err(|e| ScopeNote::Failed(e.to_string()))?;
                none.insert(opened)
            }
        };
        fetch_processes(connection, interactive)
            .await
            .map_err(|e| note_of(&e))
    }
}

/// Reads the user's processes from `own` now and then every `every`, sending each result
/// to the panel; `commands` switches to the machine's processes from `machine` and back.
///
/// A failed reading is reported and the next one tries again. Returns when the UI is gone.
pub async fn watch_processes(
    own: impl ProcessSource + Sync,
    mut machine: impl Machine,
    mut commands: mpsc::Receiver<Command>,
    out: Outbox,
    every: Duration,
) {
    let mut watch = Watch::default();
    loop {
        if !watch.read(&own, &mut machine, &out).await {
            return;
        }
        tokio::select! {
            () = sleep(every) => {}
            // A closed channel just ends this branch; the job goes on polling.
            Some(command) = commands.recv() => watch.apply(command),
        }
    }
}

#[derive(Default)]
struct Watch {
    sampler: ProcessSampler,
    scope: Scope,
    /// The next reading of the machine's processes may ask for a password.
    interactive: bool,
    /// Sent to the panel before the next reading: the scope changed.
    announce: Option<ScopeReport>,
}

impl Watch {
    fn apply(&mut self, command: Command) {
        match command {
            Command::ShowAll => {
                self.go(Scope::All, None);
                self.interactive = true;
            }
            Command::ShowOwn => self.go(Scope::Own, None),
        }
    }

    /// Changes the scope. The sampler starts afresh: the ticks of one source say
    /// nothing about the other's.
    fn go(&mut self, scope: Scope, note: Option<ScopeNote>) {
        self.scope = scope;
        self.sampler = ProcessSampler::default();
        self.announce = Some(ScopeReport { scope, note });
    }

    /// One reading and what the panel is told about it. `false` when the UI is gone.
    async fn read(
        &mut self,
        own: &(impl ProcessSource + Sync),
        machine: &mut impl Machine,
        out: &Outbox,
    ) -> bool {
        loop {
            match self.scope {
                Scope::Own => {
                    let usage = own.snapshot().map(|snapshot| self.sampler.usage(snapshot));
                    return self.send(out, usage).await;
                }
                Scope::All => {
                    let interactive = std::mem::take(&mut self.interactive);
                    match machine.processes(interactive).await {
                        Ok(snapshot) => {
                            let usage = Ok(self.sampler.usage(snapshot));
                            return self.send(out, usage).await;
                        }
                        // Go back to the user's own processes and read them right away.
                        Err(note) => self.go(Scope::Own, Some(note)),
                    }
                }
            }
        }
    }

    async fn send(
        &mut self,
        out: &Outbox,
        result: Result<Vec<sysdeck_core::host::process::ProcessUsage>, String>,
    ) -> bool {
        if let Some(report) = self.announce.take()
            && !out.send(Message::Scope(report)).await
        {
            return false;
        }
        out.send(Message::Processes(result)).await
    }
}
