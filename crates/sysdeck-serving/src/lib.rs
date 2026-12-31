//! A connection to a bus that answers the first call it is sent.
//!
//! The object server of zbus begins to listen in a task of its own. On a connection that is
//! built first and given its objects afterwards (`Connection::object_server`), a call that
//! arrives before that task has run is dropped: no reply and no error, and the caller waits
//! until it gives up. zbus says so where it documents `object_server`, and it was seen on a
//! machine with few cores, where the task ran 5 ms after the objects were registered and a call
//! came in between (`docs/design/security-audit.md`).
//!
//! Only a connection built with an object (`Builder::serve_at`) listens before it reads its
//! first message. A service of ours often cannot be built so, because its objects need the
//! connection. So [`serving`] builds the connection with an object that says nothing, which
//! starts the object server ahead of the reader, and takes that object away before it gives
//! the connection: what is registered afterwards is served from the first message on.
//!
//! [`patience`] is how long a call is waited for where there is no runtime with a timer, and
//! [`changed`] which properties a `PropertiesChanged` signal says changed.

pub mod changed;
pub mod patience;

use zbus::{Connection, connection::Builder, interface};

/// Where the object that starts the object server is, for as long as the connection is built.
const PLACE: &str = "/org/sysdeck/Serving";

/// The object that starts the object server. It has nothing to call.
struct Placeholder;

#[interface(name = "org.sysdeck.Serving1")]
impl Placeholder {}

/// Builds the connection of `builder` so that its object server listens before any message
/// is read, with no object of its own left on it.
///
/// # Errors
///
/// What `Builder::build` gives, or the object server when the placeholder cannot be taken away.
pub async fn serving(builder: Builder<'_>) -> zbus::Result<Connection> {
    let connection = builder.serve_at(PLACE, Placeholder).build().await?;
    connection
        .object_server()
        .remove::<Placeholder, _>(PLACE)
        .await?;
    Ok(connection)
}

/// The same for the bus of the session.
///
/// # Errors
///
/// As [`serving`], or no address of a session bus.
pub async fn session() -> zbus::Result<Connection> {
    serving(Builder::session()).await
}

/// The same for the bus of the system.
///
/// # Errors
///
/// As [`serving`], or no address of the system bus.
pub async fn system() -> zbus::Result<Connection> {
    serving(Builder::system()).await
}
