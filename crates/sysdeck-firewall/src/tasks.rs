//! Background tasks that feed D-Bus data to the Firewall panel.

use futures_util::StreamExt;
use sysdeck_core::{
    daemon::fetch_rules,
    dbus::ZbusSystemd,
    firewall::{self, Backend},
};
use sysdeck_panel::{Job, Outbox};
use zbus::{Connection, fdo};

use crate::{ID, Message, RulesFailure};

/// The job that keeps the service status up to date, on the system bus.
pub fn status_job() -> Job {
    Job::new(ID, |out| async move {
        match Connection::system().await {
            Ok(conn) => status(conn, out).await,
            Err(e) => {
                out.send(Message::Status(Err(e.to_string()))).await;
            }
        }
    })
}

/// The job that reads the rules from `sysdeckd` once, on the system bus. With
/// `interactive` polkit may ask the user to authenticate; a plain read never does.
pub fn rules_job(interactive: bool) -> Job {
    Job::new(ID, move |out| async move {
        match Connection::system().await {
            Ok(conn) => rules(conn, out, interactive).await,
            Err(e) => {
                let failure = RulesFailure::Other(e.to_string());
                out.send(Message::Rules(Err(failure))).await;
            }
        }
    })
}

/// Sends the firewall status now and again on every state change of its services.
///
/// Reports a failure to the panel as an error status. Returns when the UI is gone.
pub async fn status(conn: Connection, out: Outbox) {
    if let Err(e) = watch_status(&ZbusSystemd::new(conn), &out).await {
        // `send` fails only when the UI is shutting down.
        out.send(Message::Status(Err(e.to_string()))).await;
    }
}

async fn watch_status(client: &ZbusSystemd, out: &Outbox) -> zbus::Result<()> {
    let units: Vec<_> = Backend::ALL.iter().map(|b| b.unit()).collect();
    // Subscribe before the first load so no change falls between the two.
    let mut changes = client.watch_active_state(&units).await?;
    loop {
        let status = firewall::load(client).await?;
        if !out.send(Message::Status(Ok(status))).await {
            return Ok(());
        }
        if changes.next().await.is_none() {
            return Ok(());
        }
    }
}

/// Asks `sysdeckd` for the firewall rules once and sends the result to the panel.
pub async fn rules(conn: Connection, out: Outbox, interactive: bool) {
    let result = fetch_rules(&conn, interactive).await.map_err(rules_failure);
    // `send` fails only when the UI is shutting down.
    out.send(Message::Rules(result)).await;
}

/// Sorts a D-Bus error into what the user can do about it.
pub fn rules_failure(error: zbus::Error) -> RulesFailure {
    match &error {
        zbus::Error::FDO(e) => match **e {
            fdo::Error::InteractiveAuthorizationRequired(_) => RulesFailure::AuthenticationRequired,
            fdo::Error::AccessDenied(_) => RulesFailure::Denied,
            // D-Bus activation found no `sysdeckd` to start.
            fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => {
                RulesFailure::Unavailable
            }
            _ => RulesFailure::Other(error.to_string()),
        },
        _ => RulesFailure::Other(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fdo_error(e: fdo::Error) -> zbus::Error {
        zbus::Error::FDO(Box::new(e))
    }

    #[test]
    fn access_denied_means_the_user_may_not_read_the_rules() {
        let got = rules_failure(fdo_error(fdo::Error::AccessDenied("no".into())));
        assert_eq!(got, RulesFailure::Denied);
    }

    #[test]
    fn needing_to_authenticate_is_told_apart_from_being_refused() {
        let got = rules_failure(fdo_error(fdo::Error::InteractiveAuthorizationRequired(
            "ask".into(),
        )));
        assert_eq!(got, RulesFailure::AuthenticationRequired);
    }

    #[test]
    fn a_missing_service_means_sysdeckd_is_not_there() {
        for e in [
            fdo::Error::ServiceUnknown("x".into()),
            fdo::Error::NameHasNoOwner("x".into()),
        ] {
            assert_eq!(rules_failure(fdo_error(e)), RulesFailure::Unavailable);
        }
    }

    #[test]
    fn anything_else_keeps_its_message() {
        let got = rules_failure(fdo_error(fdo::Error::Failed("netlink down".into())));
        assert!(
            matches!(&got, RulesFailure::Other(m) if m.contains("netlink down")),
            "{got:?}"
        );
        let got = rules_failure(zbus::Error::Failure("odd".into()));
        assert!(
            matches!(&got, RulesFailure::Other(m) if m.contains("odd")),
            "{got:?}"
        );
    }
}
