//! One job for each thing the netplan view asks of `sysdeck-netd`. A change's job also counts
//! the seconds there are to confirm it.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use rust_i18n::t;
use sysdeck_core::{
    daemon::{apply_netplan, confirm_netplan, netplan_interfaces, revert_netplan},
    grant,
    netplan::{Change, Interface},
};
use sysdeck_panel::{Job, Outbox};
use zbus::Connection;

use crate::ID;

static TRIALS: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// From a key press: the password may be asked.
    Read,
    Change(Change),
    Keep,
    Undo,
}

#[derive(Debug)]
pub enum Answer {
    Read(Result<Vec<Interface>, String>),
    /// A change started its trial, with this number and these seconds, or was refused.
    Applied(Result<(u64, u32), String>),
    Kept(Result<(), String>),
    Undone(Result<(), String>),
    /// The seconds left of the trial with this number.
    Tick(u64, u32),
}

fn reason(error: impl std::fmt::Display) -> String {
    error
        .to_string()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

/// What `sysdeck-netd` answered, as a sentence: that it was not given the files of netplan, with
/// the command that gives them, or its own words.
pub(crate) fn said(error: zbus::Error) -> String {
    if grant::NETWORK.is_refusal(&error) {
        return t!("not_granted", command = grant::NETWORK.command()).into_owned();
    }
    reason(error)
}

/// Reads again without asking for anything.
async fn reread(conn: &Connection, out: &Outbox) {
    let found = netplan_interfaces(conn, false).await.map_err(said);
    out.send(Answer::Read(found)).await;
}

async fn change(conn: &Connection, change: &Change, out: &Outbox) {
    let seconds = match apply_netplan(conn, change, true).await {
        Ok(seconds) => seconds,
        Err(e) => {
            out.send(Answer::Applied(Err(said(e)))).await;
            return;
        }
    };
    let number = TRIALS.fetch_add(1, Ordering::Relaxed);
    out.send(Answer::Applied(Ok((number, seconds)))).await;
    for left in (0..seconds).rev() {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if !out.send(Answer::Tick(number, left)).await {
            return;
        }
    }
    reread(conn, out).await;
}

pub async fn run(conn: &Connection, request: Request, out: &Outbox) {
    match request {
        Request::Read => {
            let found = netplan_interfaces(conn, true).await.map_err(said);
            out.send(Answer::Read(found)).await;
        }
        Request::Change(wanted) => change(conn, &wanted, out).await,
        Request::Keep => {
            let done = confirm_netplan(conn).await.map_err(said);
            out.send(Answer::Kept(done)).await;
            reread(conn, out).await;
        }
        Request::Undo => {
            let done = revert_netplan(conn).await.map_err(said);
            out.send(Answer::Undone(done)).await;
            reread(conn, out).await;
        }
    }
}

pub fn job(request: Request) -> Job {
    Job::new(ID, |out| async move {
        match Connection::system().await {
            Ok(conn) => run(&conn, request, &out).await,
            Err(e) => {
                out.send(Answer::Read(Err(reason(e)))).await;
            }
        }
    })
}
