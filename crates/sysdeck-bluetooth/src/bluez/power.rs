//! Switching the adapter on or off. BlueZ refuses to power an adapter that rfkill has blocked
//! ("Blocked through rfkill"), which is what powering it off leaves behind on some machines, and
//! it answers "Busy" while it is still changing. So the block by software is lifted before
//! powering on, and a "Busy" is asked again a few times.

use std::{future::Future, path::Path, time::Duration};

use super::{ADAPTER, Bluez, object};
use crate::rfkill;

/// What BlueZ says while the adapter is in the middle of a change.
const BUSY: &str = "Busy";
/// How many times the call is made in all, and how long to wait between two.
const TRIES: usize = 3;
const PAUSE: Duration = Duration::from_millis(300);

/// Where the kernel takes rfkill events. The tests of the panel and the keys run against a fake
/// BlueZ and must not touch the radios of the machine they run on.
#[cfg(not(test))]
const RFKILL: Option<&str> = Some("/dev/rfkill");
#[cfg(test)]
const RFKILL: Option<&str> = None;

impl Bluez {
    pub(super) async fn power(&self, adapter: &str, on: bool) -> Result<(), String> {
        self.power_through(adapter, on, RFKILL.map(Path::new)).await
    }

    /// `power`, with the file of rfkill given: a test gives its own.
    async fn power_through(
        &self,
        adapter: &str,
        on: bool,
        rfkill: Option<&Path>,
    ) -> Result<(), String> {
        object(adapter)?;
        let lifted = match rfkill {
            Some(path) if on => rfkill::set_blocked(path, false),
            _ => Ok(()),
        };
        let powered = again_if_busy(|| self.set(adapter, ADAPTER, "Powered", on), PAUSE).await;
        powered.map_err(|why| explain(why, lifted))
    }
}

/// The reason, and the failure to lift the block if there was one, since it is likely why.
fn explain(why: String, lifted: std::io::Result<()>) -> String {
    match lifted {
        Ok(()) => why,
        Err(error) => format!("{why} (rfkill: {error})"),
    }
}

/// Makes the call, and again after `pause` while the answer is "Busy", up to `TRIES` calls.
async fn again_if_busy<F, Fut>(mut call: F, pause: Duration) -> Result<(), String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    let mut answer = call().await;
    for _ in 1..TRIES {
        match &answer {
            Err(why) if why == BUSY => {
                tokio::time::sleep(pause).await;
                answer = call().await;
            }
            _ => break,
        }
    }
    answer
}

#[cfg(test)]
mod tests;
