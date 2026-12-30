//! A stream that another panel hands over (the console of a machine) as a program of the
//! Terminal: it is read like the output of a program in a pseudo-terminal, so the same rules
//! apply to it. The sequences that reach outside the panel (clipboard, window title) are
//! understood and dropped, whatever the other end of the stream decides to send.

use std::io;

use sysdeck_panel::{Attach, Job};

use crate::{
    session::{Session, Size, Spawned},
    workspace::Workspace,
    writer::Writer,
};

/// What a tab says: no control characters, at most this many.
const MOST_TITLE_CHARS: usize = 16;

struct StreamSession {
    /// On a thread of its own, like a program's: a guest that stops reading would otherwise
    /// hold the loop of the TUI on each write (finding A-55 of the audit of 2026-12-29).
    input: Writer,
    title: String,
}

impl Session for StreamSession {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.input.write_all(bytes)
    }

    /// A serial line has no window to resize.
    fn resize(&mut self, _size: Size) -> io::Result<()> {
        Ok(())
    }

    fn title(&self) -> Option<String> {
        Some(self.title.clone())
    }
}

fn clean(title: &str) -> String {
    title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MOST_TITLE_CHARS)
        .collect()
}

/// Shows the stream in a tab of its own, or gives it back when there is no room for one.
pub fn open(workspace: &mut Workspace, attach: Attach) -> Result<Vec<Job>, Attach> {
    if !workspace.has_room_for_a_tab() {
        return Err(attach);
    }
    let Attach {
        title,
        input,
        output,
    } = attach;
    let session = Box::new(StreamSession {
        input: Writer::spawn(input),
        title: clean(&title),
    });
    Ok(workspace.new_tab_attached(Spawned { session, output }))
}
