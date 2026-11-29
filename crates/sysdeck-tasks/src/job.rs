//! The background job that samples the services' resource use.

use std::time::{Duration, Instant};

use sysdeck_core::{dbus::ZbusSystemd, usage::CpuSampler};
use sysdeck_panel::{Job, Outbox};
use zbus::Connection;

use crate::{ID, Message};

/// How often the list is refreshed.
pub const REFRESH: Duration = Duration::from_secs(3);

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
