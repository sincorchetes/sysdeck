//! One job for each thing the zones view asks of firewalld.

use sysdeck_panel::Job;
use zbus::Connection;

use super::{
    bus::{self, Failure},
    model::{Change, Entry, Zones},
};
use crate::{ID, Message};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Zones,
    Contents(String),
    Apply(Change),
}

#[derive(Debug)]
pub enum Answer {
    Zones(Result<Zones, Failure>),
    Contents(String, Result<Vec<Entry>, Failure>),
    Applied(Change, Result<(), Failure>),
}

pub async fn answer(conn: &Connection, request: Request) -> Answer {
    match request {
        Request::Zones => Answer::Zones(bus::zones(conn).await),
        Request::Contents(zone) => {
            let got = bus::contents(conn, &zone).await;
            Answer::Contents(zone, got)
        }
        Request::Apply(change) => {
            let done = bus::apply(conn, &change).await;
            Answer::Applied(change, done)
        }
    }
}

/// The answer when there is no system bus to ask.
fn failed(request: Request, reason: String) -> Answer {
    let failure = Failure::Other(reason);
    match request {
        Request::Zones => Answer::Zones(Err(failure)),
        Request::Contents(zone) => Answer::Contents(zone, Err(failure)),
        Request::Apply(change) => Answer::Applied(change, Err(failure)),
    }
}

pub fn job(request: Request) -> Job {
    Job::new(ID, |out| async move {
        let answer = match Connection::system().await {
            Ok(conn) => answer(&conn, request).await,
            Err(e) => failed(request, e.to_string()),
        };
        out.send(Message::Zones(answer)).await;
    })
}
