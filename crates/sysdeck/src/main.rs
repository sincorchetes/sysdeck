use std::io;

use crossterm::event::{Event, EventStream, KeyEventKind};
use futures_util::StreamExt;
use sysdeck::{app::App, ui};
use sysdeck_panel::{Job, Update};
use tokio::sync::mpsc;

#[tokio::main]
async fn main() -> io::Result<()> {
    sysdeck::i18n::init();
    let mut terminal = ratatui::init();
    let result = run(&mut terminal).await;
    ratatui::restore();
    result
}

async fn run(terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
    let (tx, mut rx) = mpsc::channel(16);
    let mut app = App::new();
    spawn_all(app.start(), &tx);

    let mut events = EventStream::new();
    while !app.should_quit {
        terminal.draw(|f| ui::draw(f, &mut app))?;
        tokio::select! {
            Some(event) = events.next() => {
                if let Event::Key(key) = event?
                    && key.kind == KeyEventKind::Press
                {
                    spawn_all(app.handle_key(key.code), &tx);
                }
            }
            Some(update) = rx.recv() => app.apply(update),
        }
    }
    Ok(())
}

/// Starts the background work the panels asked for.
fn spawn_all(jobs: Vec<Job>, tx: &mpsc::Sender<Update>) {
    for job in jobs {
        tokio::spawn(job.into_future(tx.clone()));
    }
}
