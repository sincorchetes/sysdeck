use std::io::{self, Write};

use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture, Event, EventStream, KeyEventKind},
    execute,
};
use futures_util::StreamExt;
use sysdeck::{
    app::App,
    clipboard::osc52,
    startup::{Startup, on_console},
    ui,
};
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
    let startup = Startup::load();
    startup.apply(on_console());
    let mut app = App::configured(startup);
    spawn_all(app.start(), &tx);
    let mut agent = start_agent().await;

    let mut events = EventStream::new();
    let mut mouse = MouseCapture::default();
    while !app.should_quit {
        mouse.set(app.wants_mouse())?;
        copy_requested(&mut app)?;
        terminal.draw(|f| ui::draw(f, &mut app))?;
        tokio::select! {
            Some(event) = events.next() => match event? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    spawn_all(app.handle_key_event(key), &tx);
                }
                Event::Mouse(event) => spawn_all(app.handle_mouse(event), &tx),
                _ => {}
            },
            Some(update) = rx.recv() => app.apply(update),
            Some(ask) = next_ask(&mut agent) => app.apply_ask(ask),
        }
    }
    Ok(())
}

/// Puts on the host terminal's clipboard what the panel on screen was asked to copy.
fn copy_requested(app: &mut App) -> io::Result<()> {
    if let Some(text) = app.take_clipboard() {
        let mut out = io::stdout();
        out.write_all(osc52(&text).as_bytes())?;
        out.flush()?;
    }
    Ok(())
}

/// Whether the host terminal is sending mouse events to sysdeck. It is switched on only
/// while a panel asks for the mouse (see `App::wants_mouse`), and always off again when
/// this is dropped, a panic included, so the user's terminal is never left capturing.
#[derive(Default)]
struct MouseCapture {
    on: bool,
}

impl MouseCapture {
    fn set(&mut self, on: bool) -> io::Result<()> {
        if on == self.on {
            return Ok(());
        }
        if on {
            execute!(io::stdout(), EnableMouseCapture)?;
        } else {
            execute!(io::stdout(), DisableMouseCapture)?;
        }
        self.on = on;
        Ok(())
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        let _ = self.set(false);
    }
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
