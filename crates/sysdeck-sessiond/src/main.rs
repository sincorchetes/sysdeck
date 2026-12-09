use sysdeck_core::{config::Store, session_power::SessionPower};
use sysdeck_sessiond::{idle::Idle, session::Session};
use zbus::Connection;

#[tokio::main]
async fn main() -> zbus::Result<()> {
    rust_i18n::set_locale(sysdeck_core::locale::resolve_locale(
        sys_locale::get_locale().as_deref(),
    ));
    let mut session = Session::new(Connection::system().await?, Connection::session().await?);
    // Read each time, so a choice made in the panel applies without restarting anything.
    let choices = || {
        Store::of_user().map_or_else(SessionPower::default, |store| {
            store.load().config.session_power
        })
    };
    let idle = Idle::connect()
        .inspect_err(|e| eprintln!("sysdeck-sessiond: idleness is not followed: {e}"))
        .ok();
    session.run(choices, idle).await
}
