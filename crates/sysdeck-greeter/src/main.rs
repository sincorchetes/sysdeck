//! The login screen, started by greetd, which gives it the socket in `$GREETD_SOCK`.

use std::io;

use sysdeck_core::locale::resolve_locale;
use sysdeck_entry::catalog::{Catalog, Trust, default_dirs};
use sysdeck_greeter::{ipc::Socket, run::run, screen::Screen};

fn main() -> io::Result<()> {
    // Before the terminal is taken, so the reason of a greeter not run by greetd is readable.
    let greetd = Socket::connect()?;
    let tag = sys_locale::get_locale();
    rust_i18n::set_locale(resolve_locale(tag.as_deref()));
    // Desktop entries name languages as `es_ES`, and the system may say `es-ES`.
    let locale = tag.unwrap_or_default().replace('-', "_");
    // Only places that root owns and others cannot write: a user must not be able to plant a
    // session. What is left out is told, so a machine that offers none can be understood.
    let catalog = Catalog::load(&default_dirs(), &locale, &Trust::root());
    for distrust in catalog.rejected() {
        eprintln!(
            "sysdeck-greeter: not offering {}: {:?}",
            distrust.path.display(),
            distrust.why
        );
    }
    let mut screen = Screen::new(greetd, catalog.sessions().to_vec());
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut screen, crossterm::event::read);
    ratatui::restore();
    result
}
