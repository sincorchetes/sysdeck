use std::io;

use crossterm::event::{Event, EventStream, KeyEventKind};
use futures_util::StreamExt;
use sysdeck::{
    app::{App, Msg},
    dbus::ZbusSystemd,
    firewall, ui,
};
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
    tokio::spawn(load_firewall(tx));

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

/// Reads the firewall state from systemd and reports it to the UI loop.
async fn load_firewall(tx: mpsc::Sender<Msg>) {
    let result = match ZbusSystemd::system().await {
        Ok(client) => firewall::load(&client).await,
        Err(e) => Err(e),
    };
    // The receiver is gone only when the UI is shutting down.
    let _ = tx
        .send(Msg::Firewall(result.map_err(|e| e.to_string())))
        .await;
}
