//! A stand-in for polkit on a private bus, for the tests of the services that ask it.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use zbus::{Connection, OwnedVariant, interface};

use crate::PrivateBus;

/// What a fake polkit saw in one `CheckAuthorization` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub subject_kind: String,
    pub caller: String,
    pub action: String,
    pub flags: u32,
}

/// `org.freedesktop.PolicyKit1.Authority` with a fixed answer: authorized, and needs
/// authentication.
pub struct FakePolkit {
    pub answer: (bool, bool),
    pub asked: Arc<Mutex<Vec<Asked>>>,
}

#[interface(name = "org.freedesktop.PolicyKit1.Authority")]
impl FakePolkit {
    fn check_authorization(
        &self,
        subject: (String, HashMap<String, OwnedVariant>),
        action_id: String,
        _details: HashMap<String, String>,
        flags: u32,
        _cancellation_id: String,
    ) -> (bool, bool, HashMap<String, String>) {
        let (subject_kind, details) = subject;
        let caller = details
            .get("name")
            .cloned()
            .and_then(|name| String::try_from(name).ok())
            .unwrap_or_default();
        self.asked.lock().unwrap().push(Asked {
            subject_kind,
            caller,
            action: action_id,
            flags,
        });
        (self.answer.0, self.answer.1, HashMap::new())
    }
}

/// Serves a fake polkit on `bus`; keep the connection alive while it is needed.
pub async fn serve_polkit(
    bus: &PrivateBus,
    answer: (bool, bool),
) -> (Connection, Arc<Mutex<Vec<Asked>>>) {
    let asked = Arc::new(Mutex::new(vec![]));
    let polkit = FakePolkit {
        answer,
        asked: asked.clone(),
    };
    let conn = bus
        .builder()
        .name("org.freedesktop.PolicyKit1")
        .serve_at("/org/freedesktop/PolicyKit1/Authority", polkit)
        .build()
        .await
        .unwrap();
    (conn, asked)
}
