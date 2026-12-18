//! The work on a task of its own: the bus is not asked on the thread that draws.

use sysdeck_panel::Job;
use zbus::Connection;

use crate::{
    ID,
    client::{Act, Answer, run},
};

pub fn ask(act: Act) -> Job {
    Job::new(ID, move |out| async move {
        let answer = match Connection::session().await {
            Ok(session) => run(&session, act).await,
            Err(_) => Answer {
                done: None,
                now: None,
            },
        };
        out.send((act, answer)).await;
    })
}
