//! Background tasks that feed D-Bus data to the UI loop.

use futures_util::StreamExt;
use sysdeck_core::{
    daemon::fetch_rules,
    dbus::ZbusSystemd,
    firewall::{self, Backend},
};
use tokio::sync::mpsc;
use zbus::{Connection, fdo};

use crate::app::{Msg, RulesFailure};

/// Sends the firewall status now and again on every state change of its services.
///
/// Reports a failure to the UI as an error status. Returns when the UI is gone.
pub async fn firewall(conn: Connection, tx: mpsc::Sender<Msg>) {
    if let Err(e) = watch_firewall(&ZbusSystemd::new(conn), &tx).await {
        // The receiver is gone only when the UI is shutting down.
        let _ = tx.send(Msg::Firewall(Err(e.to_string()))).await;
    }
}

async fn watch_firewall(client: &ZbusSystemd, tx: &mpsc::Sender<Msg>) -> zbus::Result<()> {
    let units: Vec<_> = Backend::ALL.iter().map(|b| b.unit()).collect();
    // Subscribe before the first load so no change falls between the two.
    let mut changes = client.watch_active_state(&units).await?;
    loop {
        let status = firewall::load(client).await?;
        if tx.send(Msg::Firewall(Ok(status))).await.is_err() {
            return Ok(());
        }
        if changes.next().await.is_none() {
            return Ok(());
        }
    }
}

/// Asks `sysdeckd` for the firewall rules once and sends the result to the UI loop.
pub async fn rules(conn: Connection, tx: mpsc::Sender<Msg>) {
    let result = fetch_rules(&conn).await.map_err(rules_failure);
    // The receiver is gone only when the UI is shutting down.
    let _ = tx.send(Msg::Rules(result)).await;
}

/// Sorts a D-Bus error into what the user can do about it.
pub fn rules_failure(error: zbus::Error) -> RulesFailure {
    match &error {
        zbus::Error::FDO(e) => match **e {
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
