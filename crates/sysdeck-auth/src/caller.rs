//! Who may ask the agent to authenticate: only the current owner of polkit's name.
//!
//! The bus policy decides who may send to the agent; this is the second check. A program
//! that could reach the agent would otherwise show a false request for a password. The
//! owner is resolved again at every call, so a name that changed hands is followed.

use zbus::{
    Connection,
    fdo::DBusProxy,
    names::{BusName, UniqueName},
};

/// The well-known name of polkit on the system bus.
pub const POLKIT_NAME: &str = "org.freedesktop.PolicyKit1";

/// Why a call was not accepted; the text is for the caller and for whoever reads the logs.
#[derive(Debug, PartialEq, Eq)]
pub struct Refused(pub String);

/// Accepts the call only when `sender` is the unique name that owns [`POLKIT_NAME`] now.
pub async fn require_polkit(
    conn: &Connection,
    sender: Option<&UniqueName<'_>>,
) -> Result<(), Refused> {
    let owner = current_owner(conn).await;
    judge(sender, owner.as_deref())
}

async fn current_owner(conn: &Connection) -> Option<String> {
    let bus = DBusProxy::new(conn).await.ok()?;
    let name = BusName::try_from(POLKIT_NAME).ok()?;
    bus.get_name_owner(name)
        .await
        .ok()
        .map(|owner| owner.to_string())
}

fn judge(sender: Option<&UniqueName<'_>>, owner: Option<&str>) -> Result<(), Refused> {
    let Some(sender) = sender else {
        return Err(Refused("refused: the call has no sender".into()));
    };
    match owner {
        None => Err(Refused(format!(
            "refused: nobody owns {POLKIT_NAME}, so {sender} cannot be polkit"
        ))),
        Some(owner) if owner == sender.as_str() => Ok(()),
        Some(owner) => Err(Refused(format!(
            "refused: {sender} is not the owner of {POLKIT_NAME} ({owner}); \
             only polkit may ask this agent to authenticate"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> UniqueName<'_> {
        UniqueName::try_from(text).unwrap()
    }

    #[test]
    fn the_owner_is_accepted() {
        assert_eq!(judge(Some(&name(":1.7")), Some(":1.7")), Ok(()));
    }

    #[test]
    fn another_sender_is_refused_and_both_names_are_in_the_text() {
        let Err(Refused(text)) = judge(Some(&name(":1.9")), Some(":1.7")) else {
            panic!("accepted");
        };
        assert!(text.contains(":1.9") && text.contains(":1.7") && text.contains(POLKIT_NAME));
    }

    #[test]
    fn nobody_owning_the_name_refuses_everyone() {
        assert!(judge(Some(&name(":1.7")), None).is_err());
    }

    #[test]
    fn a_call_without_a_sender_is_refused() {
        assert!(judge(None, Some(":1.7")).is_err());
    }

    #[test]
    fn a_prefix_of_the_owner_is_not_the_owner() {
        assert!(judge(Some(&name(":1.7")), Some(":1.70")).is_err());
    }
}
