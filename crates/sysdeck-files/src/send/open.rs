//! Opening a file with the program the user has for it, through the portal
//! (`org.freedesktop.portal.OpenURI`, on the session bus): the portal starts the program, so
//! nothing is spawned here. The file goes as an open file descriptor, so the program reads
//! exactly what was opened here, whatever happens to the path afterwards.

use std::{path::Path, sync::atomic::Ordering, time::Duration};

use zbus::{Connection, Fd, Proxy, Variant};

use super::{
    Trouble,
    bus::{Service, trouble},
    email::{PATH, REQUESTS, REQUESTS_MADE, SERVICE, answers, open_all, wait_for},
};

const OPEN_URI: &str = "org.freedesktop.portal.OpenURI";
/// How long the portal has to say the program was started (or not). A chooser the user takes
/// their time over is the reason it is long.
pub(super) const TO_ANSWER: Duration = Duration::from_secs(120);

/// Opens `path` with the user's program for it; with `choose` the portal first asks which.
/// `Ok` means the program was started.
pub(super) async fn open(
    wait: Duration,
    connection: &Connection,
    path: &Path,
    choose: bool,
) -> Result<(), Trouble> {
    let file = open_all(&[path.to_path_buf()])?.remove(0);
    let token = format!(
        "sysdeck{}_{}",
        std::process::id(),
        REQUESTS_MADE.fetch_add(1, Ordering::Relaxed)
    );
    let answers = answers(connection).await?;
    let options = std::collections::HashMap::from([
        ("handle_token", Variant::from(token)),
        ("writable", Variant::from(false)),
        ("ask", Variant::from(choose)),
    ]);
    let handle: zbus::OwnedObjectPath = Proxy::new(connection, SERVICE, PATH, OPEN_URI)
        .await
        .map_err(|e| trouble(&e, Service::Portal))?
        .call("OpenFile", &("", Fd::from(file), options))
        .await
        .map_err(|e| trouble(&e, Service::Portal))?;
    if !handle.as_str().starts_with(REQUESTS) {
        return Err(Trouble::Other(format!(
            "not a request of the portal: {handle}"
        )));
    }
    wait_for(answers, handle.as_str(), wait, Trouble::NoApplication).await
}

#[cfg(test)]
mod tests;
