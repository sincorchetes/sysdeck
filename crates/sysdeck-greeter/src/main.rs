//! The login screen. Run by greetd it finds its socket in `$GREETD_SOCK`; otherwise it talks to
//! `sysdeck-entryd`.

use std::{io, os::unix::net::UnixStream};

use sysdeck_core::locale::resolve_locale;
use sysdeck_entry::catalog::{Catalog, Session, Trust, default_dirs};
use sysdeck_greeter::{backend::Backend, entry::Entry, ipc::Socket, run::run, screen::Screen};

const ENTRY_SOCKET: &str = "/run/sysdeck/entry.sock";

fn main() -> io::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-greeter",
        "The login screen of sysdeck, for greetd.",
    );
    let tag = sys_locale::get_locale();
    rust_i18n::set_locale(resolve_locale(tag.as_deref()));
    // Both connect before the terminal is taken, so why it cannot run is readable.
    if std::env::var_os("GREETD_SOCK").is_some() {
        // Desktop entries name languages as `es_ES`, and the system may say `es-ES`.
        let locale = tag.unwrap_or_default().replace('-', "_");
        show(Socket::connect()?, local_sessions(&locale))
    } else {
        let entry = Entry::new(|| UnixStream::connect(ENTRY_SOCKET))?;
        let sessions = entry.sessions();
        show(entry, sessions)
    }
}

/// For greetd, which is told the command: only places that root owns and others cannot write are
/// read, so a user cannot plant a session. What is left out is told, so a machine that offers
/// none can be understood.
fn local_sessions(locale: &str) -> Vec<Session> {
    let catalog = Catalog::load(&default_dirs(), locale, &Trust::root());
    for distrust in catalog.rejected() {
        eprintln!(
            "sysdeck-greeter: not offering {}: {:?}",
            distrust.path.display(),
            distrust.why
        );
    }
    catalog.sessions().to_vec()
}

fn show(backend: impl Backend, sessions: Vec<Session>) -> io::Result<()> {
    let mut screen = Screen::new(backend, sessions);
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut screen, crossterm::event::read);
    ratatui::restore();
    result
}
