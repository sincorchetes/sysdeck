//! The `org.sysdeck.Ufw1` D-Bus object.

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    ufw::{NewRule, delete_args, protocol::Request},
    wire::{ACTION_UFW_MANAGE, ACTION_UFW_READ},
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::worker::Worker;

pub struct UfwService<W, A, J> {
    worker: W,
    authorizer: A,
    journal: J,
}

impl<W, A, J> UfwService<W, A, J> {
    pub fn new(worker: W, authorizer: A, journal: J) -> Self {
        Self {
            worker,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Ufw1")]
impl<W, A, J> UfwService<W, A, J>
where
    W: Worker + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    async fn list_rules(
        &self,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<Vec<String>> {
        let call = (ACTION_UFW_READ, interactive);
        self.run(
            Ok(Request::List),
            "list ufw rules",
            call,
            &header,
            connection,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn add_rule(
        &self,
        action: String,
        direction: String,
        port: String,
        protocol: String,
        from: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<Vec<String>> {
        let rule = NewRule::parse(&action, &direction, &port, &protocol, &from);
        let what = match &rule {
            Ok(rule) => format!("add ufw rule {}", rule.args().join(" ")),
            Err(_) => "add a ufw rule that cannot be".to_owned(),
        };
        let request = rule
            .map(Request::Add)
            .map_err(|part| fdo::Error::InvalidArgs(format!("not a rule: {part:?}")));
        let call = (ACTION_UFW_MANAGE, interactive);
        self.run(request, &what, call, &header, connection).await
    }

    async fn delete_rule(
        &self,
        rule: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<Vec<String>> {
        let what: String = format!("delete ufw rule {rule}")
            .chars()
            .take(200)
            .collect();
        let request = match delete_args(&rule) {
            Some(_) => Ok(Request::Delete(rule)),
            None => Err(fdo::Error::InvalidArgs("that is not a rule of ufw".into())),
        };
        let call = (ACTION_UFW_MANAGE, interactive);
        self.run(request, &what, call, &header, connection).await
    }
}

impl<W: Worker, A: Authorizer, J: Journal> UfwService<W, A, J> {
    /// What cannot be asked is refused before polkit; then polkit; then ufw. The request is
    /// noted either way.
    async fn run(
        &self,
        request: fdo::Result<Request>,
        what: &str,
        (action, interactive): (&str, bool),
        header: &Header<'_>,
        connection: &Connection,
    ) -> fdo::Result<Vec<String>> {
        // A change says which it is, with the line that goes to the journal; a read has
        // nothing to tell apart.
        let about = if action == ACTION_UFW_MANAGE {
            Details::none().with("change", what)
        } else {
            Details::none()
        };
        let call = (action, &about, interactive);
        let result = self.decide(request, call, header).await;
        let outcome = result.as_ref().map(|_| ()).map_err(Clone::clone);
        note_request(&self.journal, connection, header, what, 0, &outcome).await;
        result
    }

    async fn decide(
        &self,
        request: fdo::Result<Request>,
        (action, about, interactive): (&str, &Details, bool),
        header: &Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        let request = request?;
        require_for(&self.authorizer, header, action, about, interactive).await?;
        self.worker.ask(&request).await.map_err(fdo::Error::Failed)
    }
}
