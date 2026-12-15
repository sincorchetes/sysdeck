//! `org.freedesktop.impl.portal.ScreenCast` on the session bus: what `xdg-desktop-portal` asks
//! of the portal that backs it. Nothing is chosen here; the user is asked every time, by the
//! sharer, and nothing is remembered (`persist_mode` is not offered).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use zbus::fdo::RequestNameFlags;
use zbus::{Connection, ObjectPath, ObjectServer, OwnedVariant, Variant, interface};

use crate::screenshot::Screenshot;
use crate::sessions::{Refused, Sessions, Step, check_request};
use crate::sharer::{Kind, Outcome, Sharer, Stream, Wanted, Withdrawn};

pub const NAME: &str = "org.freedesktop.impl.portal.desktop.sysdeck";
pub const PATH: &str = "/org/freedesktop/portal/desktop";

/// The codes the frontend understands as the answer to a request.
pub(crate) const DONE: u32 = 0;
pub(crate) const CANCELLED: u32 = 1;
pub(crate) const OTHER: u32 = 2;

/// Source types, as a mask: whole screens and windows; not monitors that are made up.
const MONITOR: u32 = 1;
const WINDOW: u32 = 2;
/// Cursor modes, as a mask: the pointer is not in the picture, or is drawn in it. Not as a
/// separate stream of data (metadata): programs that ask for it are told no.
const HIDDEN: u32 = 1;
const EMBEDDED: u32 = 2;
/// The most screens one session may share.
const MOST_STREAMS: usize = 8;

pub(crate) type Results = HashMap<String, OwnedVariant>;

struct ScreenCast {
    sessions: Arc<Mutex<Sessions>>,
    sharer: Arc<dyn Sharer>,
}

impl ScreenCast {
    fn sessions(&self) -> MutexGuard<'_, Sessions> {
        // A panic while holding it cannot leave it half done: every change is one call.
        self.sessions
            .lock()
            .unwrap_or_else(|gone| gone.into_inner())
    }
}

/// What lets the program that asked take it back.
pub(crate) struct Request {
    pub(crate) withdrawn: Withdrawn,
}

#[interface(name = "org.freedesktop.impl.portal.Request")]
impl Request {
    fn close(&self) {
        self.withdrawn.withdraw();
    }
}

/// A session of a program: closing it stops what it shared.
struct Session {
    path: String,
    sessions: Arc<Mutex<Sessions>>,
    sharer: Arc<dyn Sharer>,
}

#[interface(name = "org.freedesktop.impl.portal.Session")]
impl Session {
    async fn close(&self, #[zbus(object_server)] server: &ObjectServer) {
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

#[interface(name = "org.freedesktop.impl.portal.ScreenCast")]
impl ScreenCast {
    #[zbus(property)]
    fn available_source_types(&self) -> u32 {
        MONITOR | WINDOW
    }

    #[zbus(property)]
    fn available_cursor_modes(&self) -> u32 {
        HIDDEN | EMBEDDED
    }

    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        5
    }

    async fn create_session(
        &self,
        handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        app_id: &str,
        _options: HashMap<String, OwnedVariant>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Results) {
        if check_request(handle.as_str()).is_err() {
            return (OTHER, Results::new());
        }
        let created = self.sessions().create(session_handle.as_str(), app_id);
        if let Err(refused) = created {
            return refused_answer(&refused);
        }
        let session = Session {
            path: session_handle.as_str().to_owned(),
            sessions: self.sessions.clone(),
            sharer: self.sharer.clone(),
        };
        match server.at(session_handle.as_str(), session).await {
            Ok(None) => (DONE, Results::new()),
            _ => {
                self.sessions().close(session_handle.as_str());
                (OTHER, Results::new())
            }
        }
    }

    /// What the program wants is only checked: the user decides in the window when it starts.
    fn select_sources(
        &self,
        handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        _app_id: &str,
        options: HashMap<String, OwnedVariant>,
    ) -> (u32, Results) {
        if check_request(handle.as_str()).is_err() {
            return (OTHER, Results::new());
        }
        // A program that does not say asks for screens, which is what there is.
        let types = options
            .get("types")
            .and_then(|value| u32::try_from(value.clone()).ok())
            .unwrap_or(MONITOR);
        if types & (MONITOR | WINDOW) == 0 {
            return (OTHER, Results::new());
        }
        // A program that does not say asks for no pointer. One that asks for the pointer as
        // data on the side, or for several modes at once, is told no.
        let cursor = options
            .get("cursor_mode")
            .and_then(|value| u32::try_from(value.clone()).ok())
            .unwrap_or(HIDDEN);
        if cursor != HIDDEN && cursor != EMBEDDED {
            return (OTHER, Results::new());
        }
        let wanted = Wanted {
            pointer: cursor == EMBEDDED,
            screens: types & MONITOR != 0,
            windows: types & WINDOW != 0,
            multiple: options
                .get("multiple")
                .and_then(|value| bool::try_from(value.clone()).ok())
                .unwrap_or(false),
            picture: false,
        };
        match self.sessions().select(session_handle.as_str(), wanted) {
            Ok(()) => (DONE, Results::new()),
            Err(refused) => refused_answer(&refused),
        }
    }

    async fn start(
        &self,
        handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        app_id: &str,
        _parent_window: &str,
        _options: HashMap<String, OwnedVariant>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Results) {
        if check_request(handle.as_str()).is_err() {
            return (OTHER, Results::new());
        }
        if self.sessions().step_of(session_handle.as_str()) != Some(Step::Selected) {
            return (OTHER, Results::new());
        }
        let withdrawn = Withdrawn::default();
        let request = Request {
            withdrawn: withdrawn.clone(),
        };
        let wanted = self.sessions().wanted(session_handle.as_str());
        let exported = matches!(server.at(handle.as_str(), request).await, Ok(None));
        let outcome = self
            .sharer
            .share(app_id, session_handle.as_str(), wanted, withdrawn)
            .await;
        if exported {
            let _ = server.remove::<Request, _>(handle.as_str()).await;
        }
        self.answer(session_handle.as_str(), outcome)
    }
}

impl ScreenCast {
    fn answer(&self, session: &str, outcome: Outcome) -> (u32, Results) {
        match outcome {
            Outcome::Streams(streams) if !streams.is_empty() && streams.len() <= MOST_STREAMS => {
                // The session may have been closed while the user was choosing.
                if self.sessions().advance(session, Step::Started).is_err() {
                    self.sharer.stop(session);
                    return (OTHER, Results::new());
                }
                let mut results = Results::new();
                if let Some(list) = streams_variant(&streams) {
                    results.insert("streams".to_owned(), list);
                }
                (DONE, results)
            }
            Outcome::Cancelled => (CANCELLED, Results::new()),
            Outcome::Streams(_) | Outcome::Failed => (OTHER, Results::new()),
        }
    }
}

fn refused_answer(refused: &Refused) -> (u32, Results) {
    eprintln!("xdg-desktop-portal-sysdeck: a request was refused: {refused:?}");
    (OTHER, Results::new())
}

pub(crate) fn owned<'a>(value: impl Into<Variant<'a>>) -> Option<OwnedVariant> {
    OwnedVariant::try_from(value.into()).ok()
}

/// `a(ua{sv})`: the node of each stream with where it is and how big.
fn streams_variant(streams: &[Stream]) -> Option<OwnedVariant> {
    let list: Option<Vec<(u32, Results)>> = streams
        .iter()
        .map(|stream| {
            let mut properties = Results::new();
            properties.insert("position".to_owned(), owned(stream.position)?);
            properties.insert("size".to_owned(), owned(stream.size)?);
            let kind = match stream.kind {
                Kind::Screen => MONITOR,
                Kind::Window => WINDOW,
            };
            properties.insert("source_type".to_owned(), owned(kind)?);
            Some((stream.node, properties))
        })
        .collect();
    owned(list?)
}

/// Takes the name on the bus. Fails if another portal already backs the screen sharing.
pub async fn serve(connection: &Connection, sharer: Arc<dyn Sharer>) -> zbus::Result<()> {
    let screenshot = Screenshot {
        sharer: sharer.clone(),
    };
    let service = ScreenCast {
        sessions: Arc::new(Mutex::new(Sessions::default())),
        sharer,
    };
    connection.object_server().at(PATH, service).await?;
    connection.object_server().at(PATH, screenshot).await?;
    connection
        .request_name_with_flags(NAME, RequestNameFlags::DO_NOT_QUEUE)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
