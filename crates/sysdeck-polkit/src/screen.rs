//! What the window is for: the questions of polkit, from the agent on threads of its own, to
//! the box that `sysdeck-overlay` draws.

use std::error::Error;
use std::thread;

use sysdeck_auth::prompt::{Key as AuthKey, Prompt};
use sysdeck_auth::{Ask, SystemHelper, polkit_locale, serve_session};
use sysdeck_overlay::{Content, Key, Role, Sender, channel};

use crate::paint::words;

pub fn run() -> Result<(), Box<dyn Error>> {
    let session = std::env::var("XDG_SESSION_ID").map_err(|_| "no session of logind")?;
    let (tell, asks) = channel();
    listen(session, tell);
    sysdeck_overlay::run(Asking::default(), asks)
}

/// What is asked now: the prompt of the agent, as the box shows it.
#[derive(Default)]
struct Asking(Prompt);

impl Content for Asking {
    type Event = Ask;
    const NAMESPACE: &'static str = "sysdeck-polkit";

    fn event(&mut self, ask: Ask) -> bool {
        self.0.apply(ask);
        true
    }

    fn key(&mut self, key: Key) -> bool {
        self.0.handle_key(match key {
            Key::Char(c) => AuthKey::Char(c),
            Key::Backspace => AuthKey::Backspace,
            Key::Enter => AuthKey::Enter,
            Key::Escape => AuthKey::Escape,
            // A password has no use for them.
            Key::Up | Key::Down | Key::Tab => return false,
        })
    }

    fn lines(&self) -> Option<Vec<(String, Role)>> {
        self.0.request().map(words)
    }
}

/// The agent, on threads of its own: what it asks comes to the screen. The channel closes if
/// it cannot be registered or the bus goes.
fn listen(session: String, tell: Sender<Ask>) {
    thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => return eprintln!("sysdeck-polkit: {error}"),
        };
        if let Err(error) = runtime.block_on(forward(&session, &tell)) {
            eprintln!("sysdeck-polkit: {error}");
            runtime.block_on(warn());
        }
    });
}

/// The user is told that this window does not ask for the password: polkit takes one agent for a
/// session, and if another program of the session took that place first, it is the one asked for
/// every password from now on, with nothing to show it (finding A-47 of the audit of 2026-12-29).
async fn warn() {
    let Ok(bus) = zbus::Connection::session().await else {
        return;
    };
    let hints: std::collections::HashMap<&str, zbus::Variant<'_>> =
        [("urgency", zbus::Variant::from(2_u8))].into();
    let call = (
        "sysdeck-polkit",
        0_u32,
        "dialog-warning",
        rust_i18n::t!("not_the_agent_title").into_owned(),
        rust_i18n::t!("not_the_agent").into_owned(),
        Vec::<&str>::new(),
        hints,
        0_i32,
    );
    let name = "org.freedesktop.Notifications";
    let path = "/org/freedesktop/Notifications";
    if let Err(error) = bus
        .call_method(Some(name), path, Some(name), "Notify", &call)
        .await
    {
        eprintln!("sysdeck-polkit: the user could not be told: {error}");
    }
}

async fn forward(session: &str, tell: &Sender<Ask>) -> Result<(), String> {
    let system = sysdeck_serving::system()
        .await
        .map_err(|error| error.to_string())?;
    let locale = polkit_locale(sys_locale::get_locale().as_deref());
    let mut asks = serve_session(&system, SystemHelper::default(), &locale, session)
        .await
        .map_err(|error| format!("{error:?}"))?;
    while let Some(ask) = asks.recv().await {
        if tell.send(ask).is_err() {
            break;
        }
    }
    Ok(())
}
