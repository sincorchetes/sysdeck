//! Whether a call comes from the connection that owns a well-known name now.
//!
//! A service that only one program may call (an agent that only polkit asks, a box that only the
//! keyring opens) cannot leave that to the bus policy alone: on the session bus every program of
//! the user may send to it. The owner is resolved again at every call, so a name that changed
//! hands is followed.

use zbus::{
    Connection,
    fdo::DBusProxy,
    names::{BusName, UniqueName},
};

/// Why a call was not accepted; the text is for the caller and for whoever reads the logs.
#[derive(Debug, PartialEq, Eq)]
pub struct Refused(pub String);

/// Accepts the call only when `sender` is the unique name that owns `name` now.
pub async fn require_owner(
    conn: &Connection,
    sender: Option<&UniqueName<'_>>,
    name: &str,
) -> Result<(), Refused> {
    let owner = current_owner(conn, name).await;
    judge(sender, owner.as_deref(), name)
}

async fn current_owner(conn: &Connection, name: &str) -> Option<String> {
    let bus = DBusProxy::new(conn).await.ok()?;
    let name = BusName::try_from(name).ok()?;
    bus.get_name_owner(name)
        .await
        .ok()
        .map(|owner| owner.to_string())
}

fn judge(sender: Option<&UniqueName<'_>>, owner: Option<&str>, name: &str) -> Result<(), Refused> {
    let Some(sender) = sender else {
        return Err(Refused("refused: the call has no sender".into()));
    };
    match owner {
        None => Err(Refused(format!(
            "refused: nobody owns {name}, so {sender} cannot be it"
        ))),
        Some(owner) if owner == sender.as_str() => Ok(()),
        Some(owner) => Err(Refused(format!(
            "refused: {sender} is not the owner of {name} ({owner})"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "org.example.Only1";

    fn name(text: &str) -> UniqueName<'_> {
        UniqueName::try_from(text).unwrap()
    }

    #[test]
    fn the_owner_is_accepted() {
        assert_eq!(judge(Some(&name(":1.7")), Some(":1.7"), NAME), Ok(()));
    }

    #[test]
    fn another_sender_is_refused_and_both_names_are_in_the_text() {
        let Err(Refused(text)) = judge(Some(&name(":1.9")), Some(":1.7"), NAME) else {
            panic!("accepted");
        };
        assert!(text.contains(":1.9") && text.contains(":1.7") && text.contains(NAME));
    }

    #[test]
    fn nobody_owning_the_name_refuses_everyone() {
        let Err(Refused(text)) = judge(Some(&name(":1.7")), None, NAME) else {
            panic!("accepted");
        };
        assert!(text.contains(NAME));
    }

    #[test]
    fn a_call_without_a_sender_is_refused() {
        assert!(judge(None, Some(":1.7"), NAME).is_err());
    }

    #[test]
    fn a_prefix_of_the_owner_is_not_the_owner() {
        assert!(judge(Some(&name(":1.7")), Some(":1.70"), NAME).is_err());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn on_a_bus_only_the_connection_that_holds_the_name_is_accepted() {
        let bus = sysdeck_testutil::PrivateBus::start();
        let asked = bus.connect().await;
        let holder = bus.connect().await;
        let stranger = bus.connect().await;
        let unique = |connection: &Connection| connection.unique_name().cloned();
        // Nobody holds it yet.
        assert!(
            require_owner(&asked, unique(&holder).as_deref(), NAME)
                .await
                .is_err()
        );
        holder.request_name(NAME).await.unwrap();
        assert_eq!(
            require_owner(&asked, unique(&holder).as_deref(), NAME).await,
            Ok(())
        );
        assert!(
            require_owner(&asked, unique(&stranger).as_deref(), NAME)
                .await
                .is_err()
        );
    }
}
