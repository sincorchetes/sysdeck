//! The login screen, started by greetd, which gives it the socket in `$GREETD_SOCK`.

use std::io;

use sysdeck_core::locale::resolve_locale;
use sysdeck_greeter::{
    ipc::Socket,
    run::run,
    screen::Screen,
    sessions::{default_dirs, discover},
};

fn main() -> io::Result<()> {
    // Before the terminal is taken, so the reason of a greeter not run by greetd is readable.
    let greetd = Socket::connect()?;
    let tag = sys_locale::get_locale();
    rust_i18n::set_locale(resolve_locale(tag.as_deref()));
    // Desktop entries name languages as `es_ES`, and the system may say `es-ES`.
    let sessions = discover(&default_dirs(), &tag.unwrap_or_default().replace('-', "_"));
    let mut screen = Screen::new(greetd, sessions);
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut screen, crossterm::event::read);
    ratatui::restore();
    result
}
