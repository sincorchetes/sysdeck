use std::io::{self, Write};

use crossterm::{
    event::{
        DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, EventStream, KeyEventKind,
    },
    execute,
};
use futures_util::StreamExt;
use sysdeck::{
    app::App,
    cli::Command,
    clipboard::osc52,
    clock, nested,
    startup::{Startup, on_console},
    ui,
};
use sysdeck_auth::{Ask, SystemHelper};
use sysdeck_core::nesting;
use sysdeck_panel::{Job, Update, Visibility};
use tokio::sync::mpsc;
use zbus::Connection;

#[tokio::main]
async fn main() -> io::Result<()> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    // Before anything is typed or shown: a crash leaves no core file (L12 of the security audit).
    sysdeck_core::hardening::leave_no_core_file("sysdeck");
    sysdeck::i18n::init();
    let command = match sysdeck::cli::read(
        &args,
        &rust_i18n::locale(),
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    ) {
        Ok(command) => command,
        Err(code) => std::process::exit(i32::from(code)),
    };
    let start = match command {
        Command::Dashboard => Start::Dashboard,
        Command::Terminal => Start::Terminal,
        Command::Apps => Start::Apps,
        Command::Power => Start::Power,
        Command::Panel(id) => Start::Panel(id),
        Command::CheckConfig(file) => {
            std::process::exit(sysdeck::check_config::run(
                &file,
                &mut io::stdout(),
                &mut io::stderr(),
            ));
        }
        Command::Key { flag, word } => {
            return sysdeck::desktop_keys::run(&flag, &word)
                .await
                .unwrap_or_else(|| Err(io::Error::other(format!("{flag}: not a key"))));
        }
    };
    // Said before the screen is touched: inside the Terminal panel of another sysdeck this would
    // open the Terminal panel in it, which opens another, without end.
    if matches!(start, Start::Terminal) && nesting::is_nested() {
        return Err(io::Error::other(nested::refusal()));
    }
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, start).await;
    ratatui::restore();
    result
}

/// How sysdeck was started: the dashboard, as a terminal, as a launcher or on one panel.
enum Start {
    Dashboard,
    Terminal,
    Apps,
    Power,
    Panel(String),
}

async fn run(terminal: &mut ratatui::DefaultTerminal, start: Start) -> io::Result<()> {
    let (tx, mut rx) = mpsc::channel(16);
    // Which panel is on screen, for the jobs that sample: those of the others rest.
    let visibility = Visibility::default();
    let mut startup = Startup::load();
    startup.apply(on_console());
    // Asked for by name, so a module list that leaves it out does not apply.
    match &start {
        Start::Terminal => startup.config.disabled.retain(|id| id != "terminal"),
        Start::Apps => startup.config.disabled.retain(|id| id != "apps"),
        Start::Power => startup.config.disabled.retain(|id| id != "session"),
        Start::Panel(name) => startup.config.disabled.retain(|id| id != name),
        Start::Dashboard => {}
    }
    // Inside the Terminal panel of another sysdeck there is no Terminal panel: the two would
    // open each other without end.
    if nesting::is_nested() {
        nested::leave_out_the_terminal(&mut startup);
    }
    let mut app = App::configured(startup);
    let mut jobs = Vec::new();
    match &start {
        Start::Terminal => app.start_as_terminal(),
        Start::Apps => jobs = app.start_as_launcher(),
        Start::Power => jobs = app.start_as_session_menu(),
        Start::Panel(id) => jobs = app.start_as_panel(id),
        Start::Dashboard => {}
    }
    jobs.extend(app.start());
    spawn_all(jobs, &tx, &visibility);
    let mut agent = start_agent().await;

    let mut events = EventStream::new();
    let mut modes = HostModes::default();
    while !app.should_quit {
        modes.set(app.captures_mouse(), app.wants_paste())?;
        copy_requested(&mut app)?;
        visibility.show_only(app.shown_panel());
        terminal.draw(|f| ui::draw(f, &mut app, &clock::now()))?;
        tokio::select! {
            Some(event) = events.next() => match event? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    spawn_all(app.handle_key_event(key), &tx, &visibility);
                }
                Event::Mouse(event) => spawn_all(app.handle_mouse(event), &tx, &visibility),
                Event::Paste(text) => app.paste(&text),
                _ => {}
            },
            Some(update) = rx.recv() => spawn_all(app.apply(update), &tx, &visibility),
            Some(ask) = next_ask(&mut agent) => app.apply_ask(ask),
            // Nothing to do but draw again: the clock changed.
            () = tokio::time::sleep(clock::until_next_minute()) => {}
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

/// What the host terminal was asked to send: mouse events, and pasted text as one piece.
/// The mouse is on in the dashboard and, in a panel shown alone, while it asks (see `App::captures_mouse`);
/// the paste only while a panel asks, and always off again
/// when this is dropped, a panic included, so the user's terminal is never left that way.
#[derive(Default)]
struct HostModes {
    mouse: bool,
    paste: bool,
}

impl HostModes {
    fn set(&mut self, mouse: bool, paste: bool) -> io::Result<()> {
        if mouse != self.mouse {
            if mouse {
                execute!(io::stdout(), EnableMouseCapture)?;
            } else {
                execute!(io::stdout(), DisableMouseCapture)?;
            }
            self.mouse = mouse;
        }
        if paste != self.paste {
            if paste {
                execute!(io::stdout(), EnableBracketedPaste)?;
            } else {
                execute!(io::stdout(), DisableBracketedPaste)?;
            }
            self.paste = paste;
        }
        Ok(())
    }
}

impl Drop for HostModes {
    fn drop(&mut self) {
        let _ = self.set(false, false);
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
    let connection = sysdeck_serving::system().await.ok()?;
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
fn spawn_all(jobs: Vec<Job>, tx: &mpsc::Sender<Update>, visibility: &Visibility) {
    for job in jobs {
        tokio::spawn(job.into_future_in(tx.clone(), visibility));
    }
}
