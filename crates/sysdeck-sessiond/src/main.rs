use sysdeck_core::{config::Store, session_power::SessionPower};
use sysdeck_sessiond::{
    idle::Idle,
    session::{Locker, Session},
};
use zbus::Connection;

#[tokio::main]
async fn main() -> zbus::Result<()> {
    rust_i18n::set_locale(sysdeck_core::locale::resolve_locale(
        sys_locale::get_locale().as_deref(),
    ));
    // Both are said by the unit of a desktop that needs them.
    let way = std::env::var("SYSDECK_SESSIOND_LOCK").ok();
    let locker = Locker::chosen(way.as_deref(), std::env::var("XDG_SESSION_ID").ok());
    let lock_minutes = std::env::var("SYSDECK_SESSIOND_LOCK_MINUTES")
        .ok()
        .and_then(|minutes| minutes.parse().ok());
    let mut session = Session::new(Connection::system().await?, Connection::session().await?)
        .locking_with(locker);
    // Read each time, so a choice made in the panel applies without restarting anything.
    let choices = move || {
        Store::of_user()
            .map_or_else(SessionPower::default, |store| {
                store.load().config.session_power
            })
            .locking_after(lock_minutes)
    };
    let idle = Idle::connect()
        .inspect_err(|e| eprintln!("sysdeck-sessiond: idleness is not followed: {e}"))
        .ok();
    session.run(choices, idle).await
}
