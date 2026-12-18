//! The look for printers as jobs of the panel: once on a key, and again every half minute while
//! the panel is on screen. The files are read where blocking is allowed; avahi is awaited.

use std::{sync::Arc, time::Duration};

use sysdeck_panel::{Job, Outbox};
use tokio::task::spawn_blocking;

use super::{Discovery, Found};
use crate::{ID, work::Reply};

/// How often printers are looked for while the panel is on screen.
pub const EVERY: Duration = Duration::from_secs(30);

/// One look, answered once.
pub fn ask(discovery: &Arc<dyn Discovery>) -> Job {
    let discovery = Arc::clone(discovery);
    Job::new(ID, move |out| async move {
        look_and_send(&discovery, &out).await;
    })
}

/// The same look again and again, only while the panel is on screen.
pub fn poll(discovery: &Arc<dyn Discovery>) -> Job {
    let discovery = Arc::clone(discovery);
    Job::new(ID, move |out| async move {
        out.when_shown().await;
        while look_and_send(&discovery, &out).await {
            out.rest(EVERY).await;
        }
    })
}

/// `false` when the panel is gone and the job should stop.
async fn look_and_send(discovery: &Arc<dyn Discovery>, out: &Outbox) -> bool {
    let Some(found) = look(discovery).await else {
        return false;
    };
    out.send::<Reply>(Reply::Found(found)).await
}

pub async fn look(discovery: &Arc<dyn Discovery>) -> Option<Found> {
    let files = Arc::clone(discovery);
    let usb = spawn_blocking(move || files.usb()).await.ok()?;
    let network = discovery.network().await;
    Some(Found { usb, network })
}

#[cfg(test)]
mod tests;
