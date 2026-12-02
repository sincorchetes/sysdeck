//! What the integration tests of the fan service share: a service on a private bus, a
//! journal the test reads back, and ways to look at what the client got.

use std::sync::{Arc, Mutex};

use sysdeck_audit::Journal;
use sysdeck_core::wire::{FANS_NAME, FANS_PATH};
use sysdeck_fand::{hardware::Hardware, holds::Holds, service::FanService};
use sysdeck_testutil::PrivateBus;
use zbus::{Connection, fdo};

pub type Lines = Arc<Mutex<Vec<String>>>;

/// A journal the test can read.
struct Notes(Lines);

impl Journal for Notes {
    fn note(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_owned());
    }
}

/// Serves the service on `bus` and gives the lines it writes to its journal.
pub async fn serve<H, A>(
    bus: &PrivateBus,
    holds: Arc<Holds<H>>,
    authorizer: A,
) -> (Connection, Lines)
where
    H: Hardware + Send + Sync + 'static,
    A: sysdeck_authz::Authorizer + Send + Sync + 'static,
{
    let lines = Lines::default();
    let service = FanService::new(holds, authorizer, Notes(lines.clone()));
    let server = bus
        .builder()
        .name(FANS_NAME)
        .serve_at(FANS_PATH, service)
        .build()
        .await
        .unwrap();
    (server, lines)
}

pub fn fdo_error(error: zbus::Error) -> fdo::Error {
    match error {
        zbus::Error::FDO(e) => *e,
        other => panic!("not a D-Bus error: {other:?}"),
    }
}

/// The name of a D-Bus error, to compare without caring about its message.
pub fn kind(error: &fdo::Error) -> &'static str {
    match error {
        fdo::Error::AccessDenied(_) => "AccessDenied",
        fdo::Error::InteractiveAuthorizationRequired(_) => "InteractiveAuthorizationRequired",
        fdo::Error::InvalidArgs(_) => "InvalidArgs",
        fdo::Error::NotSupported(_) => "NotSupported",
        fdo::Error::Failed(_) => "Failed",
        other => panic!("unexpected {other:?}"),
    }
}
