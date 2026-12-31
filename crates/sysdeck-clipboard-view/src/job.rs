//! The work on a task of its own: the history is not asked on the thread that draws. The panel
//! comes in at its door as it is: the TUI and the window do not make their memory private.

use sysdeck_core::clipboard::of_session;
use sysdeck_panel::Job;

use crate::{
    ID,
    client::{Act, Answer, run},
};

pub fn ask(act: Act) -> Job {
    Job::new(ID, move |out| async move {
        let answer = match of_session(|| {}).await {
            Ok(history) => run(&history, act).await,
            Err(_) => Answer {
                done: None,
                now: None,
            },
        };
        out.send((act, answer)).await;
    })
}
