//! `org.sysdeck.Keyring1.Prompter` on the session bus: where the prompter says that it is
//! there, before it makes its memory private, so that the keyring can read which program it is.
//! Any program may call it; only the installed prompter is remembered, and the others are told no.

use std::sync::Arc;

use zbus::{fdo, interface, message::Header};

use super::Identity;

pub struct Desk(Arc<dyn Identity>);

impl Desk {
    pub fn new(identity: Arc<dyn Identity>) -> Self {
        Self(identity)
    }
}

#[interface(name = "org.sysdeck.Keyring1.Prompter")]
impl Desk {
    /// The caller is the prompter and is about to make its memory private.
    async fn here(&self, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        let sender = header
            .sender()
            .ok_or_else(|| fdo::Error::AccessDenied("the call has no sender".into()))?;
        if self.0.is_the_prompter(sender.as_str()).await {
            Ok(())
        } else {
            Err(fdo::Error::AccessDenied(
                "not the installed prompter of the keyring".into(),
            ))
        }
    }
}
