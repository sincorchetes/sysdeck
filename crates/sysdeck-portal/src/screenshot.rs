//! `org.freedesktop.impl.portal.Screenshot`: a program asks for a picture of the screen. The user
//! is asked every time, in the same window as for sharing, which screen to take it of; no
//! program is ever given a picture without it. Nothing is remembered.

use std::collections::HashMap;
use std::sync::Arc;

use zbus::{Connection, ObjectPath, ObjectServer, OwnedVariant, interface, message::Header};

use crate::frontend::is_frontend;

use crate::service::{CANCELLED, DONE, OTHER, Request, Results, owned};
use crate::sessions::check_request;
use crate::sharer::{Sharer, Shot, Withdrawn};
use crate::shot::uri_of;

pub struct Screenshot {
    pub sharer: Arc<dyn Sharer>,
}

#[interface(name = "org.freedesktop.impl.portal.Screenshot")]
impl Screenshot {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        2
    }

    /// The options (`modal`, `interactive`) change nothing: the user is asked in every case.
    #[allow(clippy::too_many_arguments)]
    async fn screenshot(
        &self,
        handle: ObjectPath<'_>,
        app_id: &str,
        _parent_window: &str,
        _options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Results) {
        if !is_frontend(connection, &header).await || check_request(handle.as_str()).is_err() {
            return (OTHER, Results::new());
        }
        let withdrawn = Withdrawn::default();
        let request = Request {
            withdrawn: withdrawn.clone(),
        };
        let exported = matches!(server.at(handle.as_str(), request).await, Ok(None));
        let shot = self.sharer.shoot(app_id, withdrawn).await;
        if exported {
            let _ = server.remove::<Request, _>(handle.as_str()).await;
        }
        answer(shot)
    }

    /// Picking a color from the screen is not offered.
    fn pick_color(
        &self,
        _handle: ObjectPath<'_>,
        _app_id: &str,
        _parent_window: &str,
        _options: HashMap<String, OwnedVariant>,
    ) -> (u32, Results) {
        (OTHER, Results::new())
    }
}

fn answer(shot: Shot) -> (u32, Results) {
    match shot {
        Shot::File(path) => {
            let mut results = Results::new();
            match owned(uri_of(&path)) {
                Some(uri) => {
                    results.insert("uri".to_owned(), uri);
                    (DONE, results)
                }
                None => (OTHER, results),
            }
        }
        Shot::Cancelled => (CANCELLED, Results::new()),
        Shot::Failed => (OTHER, Results::new()),
    }
}

#[cfg(test)]
mod tests;
