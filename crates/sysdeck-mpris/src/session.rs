//! The session bus behind the `Bus` trait, and the public readers and senders that use it. Each
//! call opens the bus, does its one thing and gives up after two seconds.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::Duration;

use futures_lite::future::or;
use zbus::fdo::DBusProxy;
use zbus::proxy::CacheProperties;
use zbus::{Connection, Proxy};

use crate::control::{Bus, Command, Error, act_on, players_on};
use crate::player::{self, Player};
use crate::{MOST_PLAYERS, PATH, PLAYER, PREFIX, Status, song, status_named};

const ROOT: &str = "org.mpris.MediaPlayer2";
const PATIENCE: Duration = Duration::from_secs(2);

struct Session(Connection);

impl Session {
    async fn proxy(&self, owner: &str, interface: &'static str) -> Result<Proxy<'static>, Error> {
        zbus::proxy::Builder::new(&self.0)
            .destination(owner.to_owned())
            .path(PATH)
            .interface(interface)
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .map_err(failed)
    }
}

fn failed(error: zbus::Error) -> Error {
    Error::Bus(crate::clean(&error.to_string()))
}

async fn flag(proxy: &Proxy<'_>, property: &str) -> bool {
    proxy.get_property::<bool>(property).await.unwrap_or(false)
}

impl Bus for Session {
    async fn owners(&self) -> Result<Vec<String>, Error> {
        let bus = DBusProxy::new(&self.0).await.map_err(failed)?;
        let names = bus.list_names().await.map_err(|e| failed(e.into()))?;
        let mut owners: Vec<String> = Vec::new();
        for name in names.iter().filter(|name| name.starts_with(PREFIX)) {
            let Ok(owner) = bus.get_name_owner(name.as_ref()).await else {
                continue;
            };
            let owner = owner.to_string();
            // One program may own several names, and there are never many players.
            if !owners.contains(&owner) && owners.len() < MOST_PLAYERS {
                owners.push(owner);
            }
        }
        Ok(owners)
    }

    async fn read(&self, owner: &str) -> Result<Player, Error> {
        let root = self.proxy(owner, ROOT).await?;
        let player = self.proxy(owner, PLAYER).await?;
        // A program that says neither is not a player.
        let status = player.get_property::<String>("PlaybackStatus").await;
        let can_control = player.get_property::<bool>("CanControl").await;
        if status.is_err() && can_control.is_err() {
            return Err(Error::Gone);
        }
        let metadata = player.get_property("Metadata").await;
        let identity = root.get_property::<String>("Identity").await;
        let entry = root.get_property::<String>("DesktopEntry").await;
        Ok(Player {
            name: owner.to_owned(),
            status: status
                .ok()
                .as_deref()
                .and_then(status_named)
                .unwrap_or(Status::Stopped),
            song: metadata.ok().as_ref().and_then(song),
            can_control: can_control.unwrap_or(false),
            can_seek: flag(&player, "CanSeek").await,
            can_raise: flag(&root, "CanRaise").await,
            identity: player::identity(&identity.unwrap_or_default()),
            desktop_entry: entry.ok().as_deref().and_then(player::desktop_entry),
        })
    }

    async fn send(&self, owner: &str, command: Command) -> Result<(), Error> {
        let result = match command {
            Command::PlayPause => {
                self.proxy(owner, PLAYER)
                    .await?
                    .call_method("PlayPause", &())
                    .await
            }
            Command::Stop => {
                self.proxy(owner, PLAYER)
                    .await?
                    .call_method("Stop", &())
                    .await
            }
            Command::Seek(offset) => {
                self.proxy(owner, PLAYER)
                    .await?
                    .call_method("Seek", &(offset,))
                    .await
            }
            Command::Raise => {
                self.proxy(owner, ROOT)
                    .await?
                    .call_method("Raise", &())
                    .await
            }
        };
        result.map(|_| ()).map_err(failed)
    }
}

/// Every player on the session bus, at most 16, as each says itself now.
pub async fn players() -> Result<Vec<Player>, Error> {
    within(async { players_on(&session().await?).await }).await
}

/// The player to act on: the one that plays, else one that is paused, else any.
pub async fn best_player() -> Result<Option<Player>, Error> {
    players().await.map(player::best)
}

/// Plays or pauses the player with this unique name. Refused if it cannot be controlled.
pub async fn play_pause(name: &str) -> Result<(), Error> {
    act(name, Command::PlayPause).await
}

/// Stops the player with this unique name. Refused if it cannot be controlled.
pub async fn stop(name: &str) -> Result<(), Error> {
    act(name, Command::Stop).await
}

/// Moves the position of the player with this unique name by `offset_micros`, forward or
/// back, clamped to a minute either way. Refused if it cannot seek.
pub async fn seek(name: &str, offset_micros: i64) -> Result<(), Error> {
    act(name, Command::Seek(offset_micros)).await
}

/// Asks the player with this unique name to come to the front. Refused if it cannot.
pub async fn raise(name: &str) -> Result<(), Error> {
    act(name, Command::Raise).await
}

async fn act(name: &str, command: Command) -> Result<(), Error> {
    within(async { act_on(&session().await?, name, command).await }).await
}

async fn session() -> Result<Session, Error> {
    Connection::session().await.map(Session).map_err(failed)
}

/// `work`, unless it takes longer than the patience.
async fn within<T>(work: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
    or(work, async {
        Timer::after(PATIENCE).await;
        Err(Error::TimedOut)
    })
    .await
}

#[cfg(test)]
mod tests;

/// A wait that needs no runtime: a thread sleeps and wakes it.
struct Timer(Arc<Mutex<(bool, Option<Waker>)>>);

impl Timer {
    fn after(delay: Duration) -> Self {
        let state = Arc::new(Mutex::new((false, None::<Waker>)));
        let sleeper = Arc::clone(&state);
        thread::spawn(move || {
            thread::sleep(delay);
            let mut state = sleeper.lock().unwrap_or_else(PoisonError::into_inner);
            state.0 = true;
            if let Some(waker) = state.1.take() {
                waker.wake();
            }
        });
        Self(state)
    }
}

impl Future for Timer {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.0 {
            Poll::Ready(())
        } else {
            state.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}
