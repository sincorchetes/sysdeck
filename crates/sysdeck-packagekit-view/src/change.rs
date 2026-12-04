//! A change as a panel's job makes it: told while it is made, cancellable, and put into words
//! when it did not go well.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use rust_i18n::t;
use sysdeck_packagekit::{Collected, Error, Event, Exit, Finished, Options};
use sysdeck_panel::Outbox;
use tokio::sync::{Notify, mpsc};

/// Makes a change from a key press (so polkit may ask). What happens is sent as `told` makes it,
/// and `cancel` arriving in `requests` asks it to stop; other requests are dropped meanwhile.
/// `None` when the panel is gone.
pub async fn follow<R, M>(
    start: impl FnOnce(Options) -> BoxFuture<'static, Result<Collected, Error>> + Send,
    requests: &mut mpsc::Receiver<R>,
    cancel: &R,
    out: &Outbox,
    told: impl Fn(Event) -> M + Send,
) -> Option<Result<Finished, Error>>
where
    R: PartialEq + Send + Sync,
    M: Send + 'static,
{
    let stop = Arc::new(Notify::new());
    let (events, mut heard) = mpsc::unbounded_channel();
    let mut doing = start(Options {
        interactive: true,
        events: Some(events),
        cancel: Some(Arc::clone(&stop)),
    });
    let result = loop {
        tokio::select! {
            done = &mut doing => break done,
            Some(event) = heard.recv() => {
                if !out.send(told(event)).await {
                    return None;
                }
            }
            request = requests.recv() => match request {
                Some(request) if request == *cancel => stop.notify_one(),
                Some(_) => {}
                None => return None,
            },
        }
    };
    drop(doing);
    // What was told before it ended, which the select may not have got to.
    while let Ok(event) = heard.try_recv() {
        if !out.send(told(event)).await {
            return None;
        }
    }
    Some(result.map(Finished::from))
}

/// Why a change did not go well, in the user's words; `None` when it did.
pub fn why_not(result: &Result<Finished, Error>) -> Option<String> {
    let text = match result {
        Err(error) => t!("failed", error = error.to_string()),
        Ok(Finished {
            exit: Exit::Success,
            ..
        }) => return None,
        Ok(Finished {
            exit: Exit::Cancelled,
            ..
        }) => t!("cancelled"),
        Ok(Finished { exit, error }) => {
            let words = error.clone().unwrap_or_default();
            if matches!(*exit, Exit::NeedsSomethingElse | Exit::NeedUntrusted) {
                t!("needs_more", error = words)
            } else {
                t!("failed", error = words)
            }
        }
    };
    Some(text.into_owned())
}

#[cfg(test)]
mod tests;
