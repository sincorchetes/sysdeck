use sysdeck_core::{config::Store, session_power::SessionPower};
use sysdeck_sessiond::{
    cli::{self, Command},
    idle::Idle,
    session::{Locker, Session},
};
use zbus::Connection;

#[tokio::main]
async fn main() -> zbus::Result<()> {
    let command = cli::from_env();
    rust_i18n::set_locale(sysdeck_core::locale::resolve_locale(
        sys_locale::get_locale().as_deref(),
    ));
    let locker = Locker::of(std::env::var("XDG_SESSION_ID").ok());
    // Said by the unit of the desktop that needs it.
    let lock_minutes = std::env::var("SYSDECK_SESSIOND_LOCK_MINUTES")
        .ok()
        .and_then(|minutes| minutes.parse().ok());
    let user = sysdeck_serving::session().await?;
    let mut session = Session::new(Connection::system().await?, user.clone()).locking_with(locker);
    match sysdeck_sessiond::saver::serve(&user).await {
        Ok(holds) => session = session.holding_with(holds),
        Err(error) => {
            eprintln!("sysdeck-sessiond: programs cannot ask to keep the screen on: {error}")
        }
    }
    // Read each time, so a choice made in the panel applies without restarting anything.
    let choices = move || {
        Store::of_user()
            .map_or_else(SessionPower::default, |store| {
                store.load().config.session_power
            })
            .locking_after(lock_minutes)
    };
    // The window manager runs this when the power button is pressed, and it ends.
    if command == Command::PowerButton {
        return session.power_button_pressed(&choices()).await;
    }
    let idle = Idle::connect()
        .inspect_err(|e| eprintln!("sysdeck-sessiond: idleness is not followed: {e}"))
        .ok();
    session.run(choices, idle).await
}
