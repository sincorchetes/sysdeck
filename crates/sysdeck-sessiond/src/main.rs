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
    let locker = Locker::of(std::env::var("XDG_SESSION_ID").ok());
    // Said by the unit of the desktop that needs it.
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
    // The window manager runs this when the power button is pressed, and it ends.
    if std::env::args().nth(1).as_deref() == Some("--power-button") {
        return session.power_button_pressed(&choices()).await;
    }
    let idle = Idle::connect()
        .inspect_err(|e| eprintln!("sysdeck-sessiond: idleness is not followed: {e}"))
        .ok();
    session.run(choices, idle).await
}
