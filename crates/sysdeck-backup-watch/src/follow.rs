//! The loop: ask, publish, tell. One step asks the service of the system, publishes what it said
//! (and whether it said anything), tells the user what is worth telling, and says how long to wait
//! for the next one: **a minute at rest and five seconds while a run goes**, so the bar and the notice
//! of a copy that ends are not late and an idle desktop is not woken up often.

use std::{
    sync::{Arc, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tokio::sync::mpsc::UnboundedSender;

use crate::{
    ask::Summaries,
    notices::Notices,
    say::Say,
    service::{Published, Shared},
    settings::Settings,
    told::{Store, Told},
    words::text,
};

pub const REST: Duration = Duration::from_secs(60);
pub const GOING: Duration = Duration::from_secs(5);

pub struct Follower {
    pub asks: Arc<dyn Summaries>,
    pub published: Shared,
    pub changes: UnboundedSender<()>,
    pub say: Arc<dyn Say>,
    pub settings: Arc<dyn Settings>,
    pub store: Store,
    pub notices: Notices,
    pub told: Told,
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Follower {
    /// One step, at `now`; how long to wait before the next.
    pub async fn step(&mut self, now: u64) -> Duration {
        let asked = self.asks.summary().await;
        let after = {
            let mut published = self
                .published
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let before = *published;
            *published = match asked {
                Some(summary) => Published {
                    reachable: true,
                    summary,
                },
                None => Published {
                    reachable: false,
                    ..before
                },
            };
            if *published != before {
                let _ = self.changes.send(());
            }
            *published
        };
        if let Some(summary) = asked {
            let choices = self.settings.current();
            let before = self.told;
            let notices = self
                .notices
                .observe(&summary, now, &choices, &mut self.told);
            if self.told != before
                && let Err(error) = self.store.save(&self.told)
            {
                eprintln!("sysdeck-backup-watch: could not keep what was told: {error}");
            }
            for notice in notices {
                let (title, body) = text(&notice);
                self.say.say(&title, &body).await;
            }
        }
        if after.reachable && after.summary.running {
            GOING
        } else {
            REST
        }
    }
}
