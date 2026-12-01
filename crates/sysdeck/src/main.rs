use std::io;

use crossterm::event::{Event, EventStream, KeyEventKind};
use futures_util::StreamExt;
use sysdeck::{app::App, ui};
use sysdeck_auth::{Ask, SystemHelper};
use sysdeck_panel::{Job, Update};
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
    let mut app = App::new();
    spawn_all(app.start(), &tx);
    let mut agent = start_agent().await;

    let mut events = EventStream::new();
    while !app.should_quit {
        terminal.draw(|f| ui::draw(f, &mut app))?;
        tokio::select! {
            Some(event) = events.next() => {
                if let Event::Key(key) = event?
                    && key.kind == KeyEventKind::Press
                {
                    spawn_all(app.handle_key_event(key), &tx);
                }
            }
            Some(update) = rx.recv() => app.apply(update),
            Some(ask) = next_ask(&mut agent) => app.apply_ask(ask),
        }
    }
    Ok(())
}

/// The polkit agent of this terminal: it asks for a password when polkit needs one.
struct Agent {
    /// Keeps the agent on the bus for as long as the program runs.
    _connection: Connection,
    asks: mpsc::Receiver<Ask>,
}

/// Serves the agent on the system bus and registers it with polkit.
///
/// The agent is optional, so a failure is not an error: there may be no system bus or
/// polkit, or a desktop agent may already serve this session and polkit will use it.
/// Without an agent, what needs a password just fails with polkit's own answer.
async fn start_agent() -> Option<Agent> {
    let connection = Connection::system().await.ok()?;
    let locale = sysdeck_auth::polkit_locale(sys_locale::get_locale().as_deref());
    let asks = sysdeck_auth::serve(&connection, SystemHelper::default(), &locale)
        .await
        .ok()?;
    Some(Agent {
        _connection: connection,
        asks,
    })
}

/// The next thing the agent needs from the user; never ready when there is no agent.
async fn next_ask(agent: &mut Option<Agent>) -> Option<Ask> {
    match agent {
        Some(agent) => agent.asks.recv().await,
        None => std::future::pending().await,
    }
}

/// Starts the background work the panels asked for.
fn spawn_all(jobs: Vec<Job>, tx: &mpsc::Sender<Update>) {
    for job in jobs {
        tokio::spawn(job.into_future(tx.clone()));
    }
}
