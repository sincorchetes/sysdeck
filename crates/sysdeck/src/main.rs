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
    clipboard::osc52,
    clock, nested,
    osd::{self, Changed},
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
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = sysdeck::check_config::requested(&arguments) {
        std::process::exit(code);
    }
    if let [flag, word] = arguments.as_slice() {
        sysdeck::i18n::init();
        match flag.as_str() {
            "--brightness" => return brightness(word).await,
            "--volume" => return volume(word).await,
            "--media" => return media(word).await,
            "--touchpad" => return touchpad(word).await,
            _ => {}
        }
    }
    let start = match arguments.as_slice() {
        [] => Start::Dashboard,
        [only] if only == "--terminal" => Start::Terminal,
        [only] if only == "--apps" => Start::Apps,
        [only] if only == "--power" => Start::Power,
        [flag, id] if flag == "--panel" && ASKED_BY_NAME.contains(&id.as_str()) => {
            Start::Panel(id.clone())
        }
        _ => {
            return Err(io::Error::other(
                "usage: sysdeck [--terminal | --apps | --power | --panel wifi|vpn|ethernet|audio|\
                 bluetooth | --brightness LIGHT-DIRECTION | --volume WHAT | --media WHAT | \
                 --check-config FILE]",
            ));
        }
    };
    sysdeck::i18n::init();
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

/// `sysdeck --brightness screen-up`: one step of a light, for the keys of the desktop, with no
/// screen. Without the Display module there is no such light to set.
#[cfg(feature = "display")]
async fn brightness(word: &str) -> io::Result<()> {
    use sysdeck_display::keys::{Light, step};
    let (light, direction) = Light::parse(word).ok_or_else(|| {
        io::Error::other(
            "usage: sysdeck --brightness screen-up|screen-down|keyboard-up|keyboard-down",
        )
    })?;
    let percent = step(std::path::Path::new("/"), light, direction)
        .await
        .map_err(io::Error::other)?;
    osd::show(match light {
        Light::Screen => Changed::Screen(percent),
        Light::Keyboard => Changed::Keyboard(percent),
    })
    .await;
    Ok(())
}

#[cfg(not(feature = "display"))]
async fn brightness(_: &str) -> io::Result<()> {
    Err(io::Error::other("this build has no Display module"))
}

/// `sysdeck --volume up`: the volume keys of the desktop, as `--brightness`.
#[cfg(feature = "audio")]
async fn volume(word: &str) -> io::Result<()> {
    use sysdeck_audio::keys::{Key, Left, press};
    let key = Key::parse(word).ok_or_else(|| {
        io::Error::other("usage: sysdeck --volume up|down|mute|mic-mute|noise-cancel")
    })?;
    osd::show(match press(key).await.map_err(io::Error::other)? {
        Left::Level { percent, muted } if key == Key::MicMute => {
            Changed::Microphone { percent, muted }
        }
        Left::Level { percent, muted } => Changed::Volume { percent, muted },
        Left::NoiseCancelling(on) => Changed::NoiseCancelling(on),
    })
    .await;
    Ok(())
}

/// `sysdeck --touchpad off`: only says it, for the window manager, which turned it off.
async fn touchpad(word: &str) -> io::Result<()> {
    let on = match word {
        "on" => true,
        "off" => false,
        _ => return Err(io::Error::other("usage: sysdeck --touchpad on|off")),
    };
    osd::show(Changed::Touchpad(on)).await;
    Ok(())
}

/// `sysdeck --media next`: the media keys, for whatever is playing.
#[cfg(feature = "audio")]
async fn media(word: &str) -> io::Result<()> {
    use sysdeck_audio::media::{Key, press};
    let key = Key::parse(word)
        .ok_or_else(|| io::Error::other("usage: sysdeck --media play-pause|next|previous|stop"))?;
    press(key).await.map_err(io::Error::other)
}

#[cfg(not(feature = "audio"))]
async fn volume(_: &str) -> io::Result<()> {
    Err(io::Error::other("this build has no Audio module"))
}

#[cfg(not(feature = "audio"))]
async fn media(_: &str) -> io::Result<()> {
    Err(io::Error::other("this build has no Audio module"))
}

/// The panels the bar opens with `--panel`: the ones its indicators have a menu for. Nothing
/// else is taken from the command line.
const ASKED_BY_NAME: [&str; 6] = ["wifi", "vpn", "ethernet", "audio", "bluetooth", "backups"];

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
fn spawn_all(jobs: Vec<Job>, tx: &mpsc::Sender<Update>, visibility: &Visibility) {
    for job in jobs {
        tokio::spawn(job.into_future_in(tx.clone(), visibility));
    }
}
