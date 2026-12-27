//! The two objects that live as long as what they stand for: the request of a program while the
//! user is choosing, and the session of a program while it shares. Both are closed by the
//! frontend, and only by it.

use std::sync::{Arc, Mutex};

use zbus::{Connection, ObjectServer, interface, message::Header};

use crate::frontend::is_frontend;
use crate::sessions::Sessions;
use crate::sharer::{Sharer, Withdrawn};

/// What lets the program that asked take it back.
pub(crate) struct Request {
    pub(crate) withdrawn: Withdrawn,
}

#[interface(name = "org.freedesktop.impl.portal.Request")]
impl Request {
    async fn close(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) {
        if is_frontend(connection, &header).await {
            self.withdrawn.withdraw();
        }
    }
}

/// A session of a program: closing it stops what it shared.
pub(super) struct Session {
    pub(super) path: String,
    pub(super) sessions: Arc<Mutex<Sessions>>,
    pub(super) sharer: Arc<dyn Sharer>,
}

#[interface(name = "org.freedesktop.impl.portal.Session")]
impl Session {
    async fn close(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(object_server)] server: &ObjectServer,
    ) {
        if !is_frontend(connection, &header).await {
            return;
        }
        let was_open = self
            .sessions
            .lock()
            .unwrap_or_else(|gone| gone.into_inner())
            .close(&self.path);
        if was_open {
            self.sharer.stop(&self.path);
        }
        // Only fails if it is gone already.
        let _ = server.remove::<Session, _>(self.path.as_str()).await;
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        1
    }
}
