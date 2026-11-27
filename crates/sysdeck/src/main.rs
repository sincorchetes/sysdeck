use std::io;

use crossterm::event::{Event, EventStream, KeyEventKind};
use futures_util::StreamExt;
use sysdeck::{
    app::{App, Msg},
    tasks, ui,
};
use tokio::sync::mpsc;
use zbus::Connection;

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
    tokio::spawn(firewall_task(tx));

    let mut app = App::new();
    let mut events = EventStream::new();
    while !app.should_quit {
        terminal.draw(|f| ui::draw(f, &app))?;
        tokio::select! {
            Some(event) = events.next() => {
                if let Event::Key(key) = event?
                    && key.kind == KeyEventKind::Press
                {
                    app.handle_key(key.code);
                }
            }
            Some(msg) = rx.recv() => app.apply(msg),
        }
    }
    Ok(())
}

/// Connects to the system bus and keeps the firewall status up to date.
async fn firewall_task(tx: mpsc::Sender<Msg>) {
    match Connection::system().await {
        Ok(conn) => tasks::firewall(conn, tx).await,
        // The receiver is gone only when the UI is shutting down.
        Err(e) => {
            let _ = tx.send(Msg::Firewall(Err(e.to_string()))).await;
        }
    }
}
