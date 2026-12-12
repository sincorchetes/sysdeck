//! The work the panel starts: reading what the machine can do, and doing what was chosen.

use sysdeck_panel::Job;

use crate::{ID, bus::Logind, model::Choice};

/// What the jobs tell the panel.
#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    /// What the machine can do, in the order of the menu.
    Available(Vec<Choice>),
    /// What was chosen has been done, or why not.
    Done(Choice, Result<(), String>),
}

pub fn read<L: Logind>(logind: L) -> Job {
    Job::new(ID, move |out| async move {
        let mut can = Vec::new();
        for choice in Choice::ALL {
            if logind.can(choice).await {
                can.push(choice);
            }
        }
        out.send(Message::Available(can)).await;
    })
}

pub fn run<L: Logind>(logind: L, choice: Choice) -> Job {
    Job::new(ID, move |out| async move {
        let done = logind.run(choice).await;
        out.send(Message::Done(choice, done)).await;
    })
}
