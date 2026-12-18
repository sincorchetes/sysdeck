//! The subscriptions of cupsd to its events, and `Restart-Job`: what the service of the session
//! needs to be told that something changed instead of asking all the time. A subscription is
//! made with `notify-recipient-uri` `dbus:`, which makes cupsd emit `org.cups.cupsd.Notifier` on
//! the system bus; **what a signal says is never taken as the state** (a stranger can choose the
//! text of a job), it only wakes the service to read the state over IPP.
//!
//! A subscription always has a lease, bounded here (`LEAST_LEASE` to `MOST_LEASE` seconds), so
//! one that nobody renews goes away by itself and cupsd is not left with orphans; one that cupsd
//! forgot (it restarted) answers "not found" when it is renewed, and the caller makes a new one.

use std::time::Duration;

use crate::{
    client::Client,
    codes::operation,
    error::Error,
    types::JobId,
    wire::{Attribute, Group, GroupKind, StringKind},
};

/// The shortest lease that is asked for, in seconds.
pub const LEAST_LEASE: u32 = 60;
/// The longest lease that is asked for, in seconds (a day).
pub const MOST_LEASE: u32 = 86_400;

/// The id of a subscription: a positive `i32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SubscriptionId(i32);

impl SubscriptionId {
    pub fn new(id: i32) -> Option<Self> {
        (id > 0).then_some(Self(id))
    }

    pub fn get(self) -> i32 {
        self.0
    }
}

/// The events that the service wants to hear of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    JobCreated,
    JobStateChanged,
    PrinterStateChanged,
    PrinterStopped,
}

impl Event {
    fn keyword(self) -> &'static str {
        match self {
            Self::JobCreated => "job-created",
            Self::JobStateChanged => "job-state-changed",
            Self::PrinterStateChanged => "printer-state-changed",
            Self::PrinterStopped => "printer-stopped",
        }
    }
}

/// The lease in seconds, kept between the bounds.
fn lease_seconds(lease: Duration) -> i32 {
    let seconds = lease.as_secs().clamp(LEAST_LEASE.into(), MOST_LEASE.into());
    i32::try_from(seconds).unwrap_or(i32::MAX)
}

impl Client {
    /// `Create-Printer-Subscription` for the events of every printer, to be told over D-Bus. The
    /// lease is kept between [`LEAST_LEASE`] and [`MOST_LEASE`] seconds.
    pub fn create_subscription(
        &self,
        events: &[Event],
        lease: Duration,
    ) -> Result<SubscriptionId, Error> {
        if events.is_empty() {
            return Err(Error::Invalid("a subscription needs an event"));
        }
        let words: Vec<&str> = events.iter().map(|event| event.keyword()).collect();
        let asked = Group::new(
            GroupKind::Subscription,
            vec![
                Attribute::string("notify-recipient-uri", StringKind::Uri, "dbus:"),
                Attribute::keywords("notify-events", &words),
                Attribute::integer("notify-lease-duration", lease_seconds(lease)),
            ],
        );
        let answer = self.call_with_groups(
            "/",
            operation::CREATE_PRINTER_SUBSCRIPTION,
            vec![self.root_printer_uri(), self.user_name()],
            vec![asked],
            Vec::new(),
        )?;
        answer
            .groups_of(GroupKind::Subscription)
            .find_map(|group| group.attribute("notify-subscription-id")?.first()?.as_i32())
            .and_then(SubscriptionId::new)
            .ok_or(Error::Malformed("subscription id"))
    }

    /// `Renew-Subscription`. If cupsd forgot the subscription (it restarted) the answer is "not
    /// found" and the caller makes another.
    pub fn renew_subscription(&self, id: SubscriptionId, lease: Duration) -> Result<(), Error> {
        let asked = Group::new(
            GroupKind::Subscription,
            vec![Attribute::integer(
                "notify-lease-duration",
                lease_seconds(lease),
            )],
        );
        self.call_with_groups(
            "/",
            operation::RENEW_SUBSCRIPTION,
            self.subscription_attributes(id),
            vec![asked],
            Vec::new(),
        )
        .map(drop)
    }

    /// `Cancel-Subscription`.
    pub fn cancel_subscription(&self, id: SubscriptionId) -> Result<(), Error> {
        self.call(
            "/",
            operation::CANCEL_SUBSCRIPTION,
            self.subscription_attributes(id),
            Vec::new(),
        )
        .map(drop)
    }

    /// `Restart-Job`, for a job the caller owns: prints it again if cupsd still holds its
    /// document (otherwise "not possible"). It never sends data: what is printed again is what
    /// cupsd kept. The caller checks that the id still is the job it showed (owner and uuid)
    /// before it asks.
    pub fn restart_job(&self, id: JobId) -> Result<(), Error> {
        self.call(
            "/jobs/",
            operation::RESTART_JOB,
            self.job_attributes(id),
            Vec::new(),
        )
        .map(drop)
    }

    fn root_printer_uri(&self) -> Attribute {
        Attribute::string("printer-uri", StringKind::Uri, "ipp://localhost/")
    }

    fn user_name(&self) -> Attribute {
        Attribute::string("requesting-user-name", StringKind::Name, self.user())
    }

    fn subscription_attributes(&self, id: SubscriptionId) -> Vec<Attribute> {
        vec![
            self.root_printer_uri(),
            Attribute::integer("notify-subscription-id", id.get()),
            self.user_name(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lease_is_kept_between_its_bounds() {
        assert_eq!(lease_seconds(Duration::ZERO), 60);
        assert_eq!(lease_seconds(Duration::from_secs(59)), 60);
        assert_eq!(lease_seconds(Duration::from_secs(60)), 60);
        assert_eq!(lease_seconds(Duration::from_secs(3600)), 3600);
        assert_eq!(lease_seconds(Duration::from_secs(86_400)), 86_400);
        assert_eq!(lease_seconds(Duration::from_secs(86_401)), 86_400);
        assert_eq!(lease_seconds(Duration::MAX), 86_400);
    }

    #[test]
    fn a_subscription_id_is_positive() {
        assert!(SubscriptionId::new(0).is_none());
        assert!(SubscriptionId::new(-3).is_none());
        assert_eq!(SubscriptionId::new(7).unwrap().get(), 7);
    }

    #[test]
    fn every_event_has_its_own_keyword() {
        let words: Vec<_> = [
            Event::JobCreated,
            Event::JobStateChanged,
            Event::PrinterStateChanged,
            Event::PrinterStopped,
        ]
        .map(Event::keyword)
        .to_vec();
        assert_eq!(
            words,
            [
                "job-created",
                "job-state-changed",
                "printer-state-changed",
                "printer-stopped"
            ]
        );
    }
}
