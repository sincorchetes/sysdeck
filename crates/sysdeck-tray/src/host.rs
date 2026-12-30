//! The host: follows the watcher and reads each item it lists, and tells the bar when one is
//! added, changes or goes. What an item says is untrusted, see [`crate::item`].

use std::path::PathBuf;
use std::time::Duration;

use futures_lite::StreamExt;
use futures_lite::stream;
use sysdeck_serving::patience;
use zbus::fdo::{DBusProxy, PropertiesProxy, RequestNameFlags, RequestNameReply};
use zbus::message::Type;
use zbus::names::InterfaceName;
use zbus::{Connection, MatchRule, Message, MessageStream, Proxy};

use crate::address::Address;
use crate::item::Item;
use crate::watcher::{self, MOST_ITEMS, Watcher};
use crate::{Event, theme};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
/// How long an item is waited for when it is read.
const PATIENCE: Duration = Duration::from_secs(2);
/// What an item says that changes how it looks.
const CHANGES: [&str; 6] = [
    "NewIcon",
    "NewToolTip",
    "NewTitle",
    "NewStatus",
    "NewAttentionIcon",
    "NewOverlayIcon",
];

struct Known {
    address: Address,
    owner: String,
}

/// Where the icons are, from the environment of the session.
pub fn theme_roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data_home = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|d| d.starts_with('/'));
    let dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let mut roots = theme::roots(None, home.as_deref(), &dirs);
    roots.extend(data_home.map(|d| PathBuf::from(d).join("icons")));
    roots
}

pub async fn listen(
    connection: &Connection,
    mut on: impl FnMut(Event) -> bool,
) -> zbus::Result<()> {
    let serving = serve(connection).await;
    let signals = rule(Some(WATCHER), "org.kde.StatusNotifierWatcher")?;
    let items = rule(None, ITEM)?;
    let owners = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .build()?;
    // All are listened to before the items already there are asked, to miss nothing.
    let signals = MessageStream::for_match_rule(signals, connection, None).await?;
    let items = MessageStream::for_match_rule(items, connection, None).await?;
    let owners = MessageStream::for_match_rule(owners, connection, None).await?;
    let host = format!("org.kde.StatusNotifierHost-{}", std::process::id());
    connection.request_name(host.as_str()).await?;
    let watcher = Proxy::new(connection, WATCHER, watcher::PATH, WATCHER).await?;
    watcher
        .call_method("RegisterStatusNotifierHost", &(host.as_str(),))
        .await?;

    let themes = theme_roots();
    let mut known: Vec<Known> = Vec::new();
    let listed = if serving {
        // Asking ourselves over the bus would wait on this very loop.
        let served = connection
            .object_server()
            .interface::<_, Watcher>(watcher::PATH)
            .await?;
        served.get().await.listings()
    } else {
        watcher
            .get_property::<Vec<String>>("RegisteredStatusNotifierItems")
            .await
            .unwrap_or_default()
    };
    for listing in listed {
        if let Some(event) = add(connection, &mut known, &listing, &themes).await
            && !on(event)
        {
            return Ok(());
        }
    }
    let mut messages = stream::or(stream::or(signals, items), owners);
    while let Some(Ok(message)) = messages.next().await {
        let events = react(connection, &mut known, &message, serving, &themes).await;
        for event in events {
            if !on(event) {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Serves the watcher unless another one is on the bus. Says whether it does.
async fn serve(connection: &Connection) -> bool {
    let objects = connection.object_server();
    if matches!(
        objects.at(watcher::PATH, Watcher::default()).await,
        Ok(None)
    ) {
        let flags = RequestNameFlags::DO_NOT_QUEUE;
        let reply = connection
            .request_name_with_flags(watcher::NAME, flags)
            .await;
        if matches!(reply, Ok(RequestNameReply::PrimaryOwner)) {
            return true;
        }
        let _ = objects.remove::<Watcher, _>(watcher::PATH).await;
    }
    false
}

fn rule(sender: Option<&str>, interface: &str) -> zbus::Result<MatchRule<'static>> {
    let builder = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(interface.to_owned());
    let builder = match sender {
        Some(sender) => builder.sender(sender.to_owned()),
        None => builder,
    };
    builder.build()
}

async fn react(
    connection: &Connection,
    known: &mut Vec<Known>,
    message: &Message,
    serving: bool,
    themes: &[PathBuf],
) -> Vec<Event> {
    let header = message.header();
    let (Some(member), Some(sender)) = (header.member(), header.sender()) else {
        return Vec::new();
    };
    match member.as_str() {
        "StatusNotifierItemRegistered" => {
            let listing = message.body().deserialize::<String>().unwrap_or_default();
            add(connection, known, &listing, themes)
                .await
                .into_iter()
                .collect()
        }
        "StatusNotifierItemUnregistered" => {
            let listing = message.body().deserialize::<String>().unwrap_or_default();
            let address = Address::listed(&listing);
            remove(known, |k| Some(&k.address) == address.as_ref())
        }
        "NameOwnerChanged" => {
            let Ok((_, old, new)) = message.body().deserialize::<(String, String, String)>() else {
                return Vec::new();
            };
            if !new.is_empty() || old.is_empty() {
                return Vec::new();
            }
            if serving {
                forget(connection, &old).await;
            }
            remove(known, |k| k.owner == old)
        }
        name if CHANGES.contains(&name) => {
            let path = header.path().map(ToString::to_string).unwrap_or_default();
            let at = known
                .iter()
                .position(|k| k.owner == sender.as_str() && k.address.path == path);
            match at {
                Some(at) => read(connection, &known[at].address, themes)
                    .await
                    .map(Event::Changed)
                    .into_iter()
                    .collect(),
                None => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// What the watcher we serve listed from an owner that left goes, and its listeners are told.
async fn forget(connection: &Connection, owner: &str) {
    let Ok(watcher) = connection
        .object_server()
        .interface::<_, Watcher>(watcher::PATH)
        .await
    else {
        return;
    };
    let gone = watcher.get_mut().await.forget(owner);
    for listing in gone {
        let _ =
            Watcher::status_notifier_item_unregistered(watcher.signal_emitter(), &listing).await;
    }
}

fn remove(known: &mut Vec<Known>, gone: impl Fn(&Known) -> bool) -> Vec<Event> {
    let events = known
        .iter()
        .filter(|k| gone(k))
        .map(|k| Event::Removed(k.address.clone()))
        .collect();
    known.retain(|k| !gone(k));
    events
}

async fn add(
    connection: &Connection,
    known: &mut Vec<Known>,
    listing: &str,
    themes: &[PathBuf],
) -> Option<Event> {
    let address = Address::listed(listing)?;
    if known.len() >= MOST_ITEMS || known.iter().any(|k| k.address == address) {
        return None;
    }
    let name = address.name.as_str().try_into().ok()?;
    let owner = DBusProxy::new(connection)
        .await
        .ok()?
        .get_name_owner(name)
        .await
        .ok()?;
    let item = read(connection, &address, themes).await?;
    known.push(Known {
        address,
        owner: owner.to_string(),
    });
    Some(Event::Added(item))
}

/// What the item says of itself, if it says it within [`PATIENCE`]: one that never answers
/// does not hold the tray (finding A-52 of the audit of 2026-12-29).
async fn read(connection: &Connection, address: &Address, themes: &[PathBuf]) -> Option<Item> {
    let asked = async {
        let properties = PropertiesProxy::builder(connection)
            .destination(address.name.as_str())
            .path(address.path.as_str())
            .build()
            .await
            .ok()?;
        properties
            .get_all(InterfaceName::from_static_str_unchecked(ITEM))
            .await
            .ok()
    };
    let all = patience::within(PATIENCE, asked).await??;
    Some(Item::read(address.clone(), &all, themes))
}
