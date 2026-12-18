//! The subscription that makes cupsd emit its notifier: asked at the start, renewed at half its
//! lease, made again if cupsd forgot it (it restarted) and cancelled when the service ends. If
//! cupsd refuses (a build with no D-Bus notifier) the service says so once in the journal and asks
//! again each [`Lease::retry`], never faster; without it the service still follows by the clock.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use sysdeck_ipp::SubscriptionId;

use crate::cups::Cups;

/// The subscription that is alive now, to be cancelled when the service ends.
pub type Current = Arc<Mutex<Option<SubscriptionId>>>;

#[derive(Clone, Copy)]
pub struct Lease {
    pub length: Duration,
    /// How long to wait before asking again after a refusal.
    pub retry: Duration,
}

impl Default for Lease {
    fn default() -> Self {
        Self {
            length: Duration::from_secs(3600),
            retry: Duration::from_secs(60),
        }
    }
}

fn remember(current: &Current, id: Option<SubscriptionId>) {
    *current.lock().unwrap_or_else(PoisonError::into_inner) = id;
}

async fn on_a_thread<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(job).await.ok()
}

async fn new_subscription(cups: &Arc<dyn Cups>, lease: Lease) -> SubscriptionId {
    let mut said = false;
    loop {
        let asked = cups.clone();
        if let Some(Ok(id)) = on_a_thread(move || asked.subscribe(lease.length)).await {
            return id;
        }
        if !said {
            eprintln!("sysdeck-printingd: cupsd gives no subscription, following by the clock");
            said = true;
        }
        tokio::time::sleep(lease.retry).await;
    }
}

/// Keeps a subscription for as long as the service runs.
pub async fn keep(cups: Arc<dyn Cups>, lease: Lease, current: Current) {
    loop {
        let id = new_subscription(&cups, lease).await;
        remember(&current, Some(id));
        loop {
            tokio::time::sleep(lease.length / 2).await;
            let renewing = cups.clone();
            if !matches!(
                on_a_thread(move || renewing.renew(id, lease.length)).await,
                Some(Ok(()))
            ) {
                remember(&current, None);
                break;
            }
        }
    }
}

/// Cancels the subscription that is alive, if there is one. Whether cupsd answers or not, it ends:
/// the lease would end the subscription anyway.
pub async fn cancel(cups: Arc<dyn Cups>, current: &Current) {
    let alive = current
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(id) = alive {
        let _ = on_a_thread(move || cups.unsubscribe(id)).await;
    }
}

#[cfg(test)]
mod tests;
