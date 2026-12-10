//! The loop of the login screen: draw it, wait for an event, give it to the screen, until
//! greetd takes the session. The events come from a function, so a test can script them.

use std::io;

use crossterm::event::{Event, KeyEventKind};
use ratatui::{Terminal, backend::Backend};

use crate::{backend::Backend as Login, screen::Screen, view::draw};

/// Runs `screen` until the session it asked for is started. An error of the terminal or of
/// `next` ends it: greetd then starts the greeter again, which is better than a dead screen.
pub fn run<B, G>(
    terminal: &mut Terminal<B>,
    screen: &mut Screen<G>,
    mut next: impl FnMut() -> io::Result<Event>,
) -> io::Result<()>
where
    B: Backend,
    B::Error: std::error::Error + Send + Sync + 'static,
    G: Login,
{
    loop {
        terminal
            .draw(|frame| draw(frame, screen))
            .map_err(io::Error::other)?;
        if screen.is_done() {
            return Ok(());
        }
        // A resize or anything else that is not a key only needs the redraw.
        if let Event::Key(key) = next()?
            && key.kind != KeyEventKind::Release
        {
            screen.key(key);
        }
    }
}

#[cfg(test)]
mod tests;
