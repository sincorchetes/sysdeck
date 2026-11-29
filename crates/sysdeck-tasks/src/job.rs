//! The background job that samples the services' resource use.

use std::time::{Duration, Instant};

use sysdeck_core::{
    dbus::ZbusSystemd,
    host::{
        CoreSampler, HostSource, ProcHost,
        process::{ProcFsProcesses, ProcessSampler, ProcessSource},
    },
    usage::CpuSampler,
};
use sysdeck_panel::{Job, Outbox};
use zbus::Connection;

use crate::{ID, Message};

/// How often the list is refreshed.
pub const REFRESH: Duration = Duration::from_secs(3);

/// How often the machine's meters are refreshed.
pub const HOST_REFRESH: Duration = Duration::from_secs(1);

/// How often the process list is refreshed.
pub const PROCESS_REFRESH: Duration = Duration::from_secs(2);

/// The job that reads every process from `/proc` every [`PROCESS_REFRESH`].
pub fn process_job() -> Job {
    Job::new(ID, |out| {
        watch_processes(ProcFsProcesses::new(), out, PROCESS_REFRESH)
    })
}

/// Reads `source` now and then every `every`, sending each result to the panel.
///
/// A failed reading is reported and the next one tries again. Returns when the UI is
/// gone. Reading `/proc` is a few thousand tiny files, so it is done inline too.
pub async fn watch_processes(source: impl ProcessSource, out: Outbox, every: Duration) {
    let mut sampler = ProcessSampler::default();
    loop {
        let result = source.snapshot().map(|reading| sampler.usage(reading));
        if !out.send(Message::Processes(result)).await {
            return;
        }
        tokio::time::sleep(every).await;
    }
}

/// The job that reads the machine's CPU, memory and load every [`HOST_REFRESH`].
pub fn host_job() -> Job {
    Job::new(ID, |out| watch_host(ProcHost::new(), out, HOST_REFRESH))
}

/// Reads `source` now and then every `every`, sending each result to the panel.
///
/// A failed reading is reported and the next one tries again. Returns when the UI is
/// gone. The `/proc` files are tiny, so reading them inline does not stall the runtime.
pub async fn watch_host(source: impl HostSource, out: Outbox, every: Duration) {
    let mut sampler = CoreSampler::default();
    loop {
        let result = source.snapshot().map(|reading| sampler.usage(reading));
        if !out.send(Message::Host(result)).await {
            return;
        }
        tokio::time::sleep(every).await;
    }
}

/// The job that samples on the system bus every [`REFRESH`], for as long as the UI lives.
pub fn usage_job() -> Job {
    Job::new(ID, |out| async move {
        match Connection::system().await {
            Ok(conn) => watch(conn, out, REFRESH).await,
            Err(e) => {
                out.send(Message::Usage(Err(e.to_string()))).await;
            }
        }
    })
}

/// Samples now and then every `every`, sending each result to the panel.
///
/// A failed sample is reported and the next one tries again, so a briefly missing
/// systemd does not end the job. Returns when the UI is gone.
pub async fn watch(conn: Connection, out: Outbox, every: Duration) {
    let client = ZbusSystemd::new(conn);
    let mut sampler = CpuSampler::default();
    loop {
        let result = client
            .service_usage()
            .await
            .map(|mut units| {
                sampler.fill(&mut units, Instant::now());
                units
            })
            .map_err(|e| e.to_string());
        if !out.send(Message::Usage(result)).await {
            return;
        }
        tokio::time::sleep(every).await;
    }
}
