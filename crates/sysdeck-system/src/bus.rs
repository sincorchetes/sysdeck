//! The conversation with `systemd-hostnamed`, `systemd-timedated` and `systemd-localed` over the
//! system bus.
//!
//! The three ask polkit themselves when something is changed (`org.freedesktop.hostname1.*`,
//! `timedate1.*`, `locale1.*`), and every change here comes from a key press, so they may ask the
//! user to authenticate. What is typed is checked first by `sysdeck_core::system_settings`.

use std::{path::PathBuf, sync::Arc};

use sysdeck_core::system_settings as check;
use tokio::sync::OnceCell;
use zbus::{Connection, Proxy};

use crate::model::{Host, Locale, MAX_VARIABLES, MAX_ZONES, Snapshot, Time, clean, variable};

type Place = (&'static str, &'static str, &'static str);

const HOSTNAME: Place = (
    "org.freedesktop.hostname1",
    "/org/freedesktop/hostname1",
    "org.freedesktop.hostname1",
);
const TIMEDATE: Place = (
    "org.freedesktop.timedate1",
    "/org/freedesktop/timedate1",
    "org.freedesktop.timedate1",
);
const LOCALE: Place = (
    "org.freedesktop.locale1",
    "/org/freedesktop/locale1",
    "org.freedesktop.locale1",
);

/// What the user can ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Read everything again.
    Refresh,
    SetHostname(String),
    SetPretty(String),
    SetZone(String),
    SetNtp(bool),
    SetLanguage(String),
    SetKeymap(String),
}

impl Command {
    /// Whether what it does is not announced by a signal, so the state is read again after it.
    pub fn rereads(&self) -> bool {
        !matches!(self, Command::Refresh)
    }
}

#[derive(Clone)]
pub struct System {
    connection: Connection,
    /// The time zones of the machine, asked for once.
    zones: Arc<OnceCell<Vec<String>>>,
    /// A file that is there on NixOS and on nothing else.
    declarative: PathBuf,
}

async fn proxy(connection: &Connection, place: Place) -> zbus::Result<Proxy<'_>> {
    Proxy::new(connection, place.0, place.1, place.2).await
}

impl System {
    pub fn new(connection: Connection) -> Self {
        Self::reading(connection, "/etc/NIXOS".into())
    }

    pub fn reading(connection: Connection, declarative: PathBuf) -> Self {
        Self {
            connection,
            zones: Arc::default(),
            declarative,
        }
    }

    async fn host(&self) -> zbus::Result<Host> {
        let p = proxy(&self.connection, HOSTNAME).await?;
        let text =
            async |name: &str| clean(&p.get_property::<String>(name).await.unwrap_or_default());
        Ok(Host {
            hostname: clean(&p.get_property::<String>("Hostname").await?),
            static_name: text("StaticHostname").await,
            pretty: text("PrettyHostname").await,
            chassis: text("Chassis").await,
            os: text("OperatingSystemPrettyName").await,
            kernel: text("KernelRelease").await,
        })
    }

    async fn time(&self) -> zbus::Result<Time> {
        let p = proxy(&self.connection, TIMEDATE).await?;
        let flag = async |name: &str| p.get_property::<bool>(name).await.unwrap_or(false);
        Ok(Time {
            zone: clean(&p.get_property::<String>("Timezone").await?),
            usec: p.get_property::<u64>("TimeUSec").await.unwrap_or(0),
            ntp: flag("NTP").await,
            can_ntp: flag("CanNTP").await,
            synchronized: flag("NTPSynchronized").await,
            local_rtc: flag("LocalRTC").await,
        })
    }

    async fn locale(&self) -> zbus::Result<Locale> {
        let p = proxy(&self.connection, LOCALE).await?;
        let entries: Vec<String> = p.get_property("Locale").await?;
        let variables: Vec<String> = entries
            .iter()
            .filter_map(|e| variable(e))
            .take(MAX_VARIABLES)
            .collect();
        let lang = variables
            .iter()
            .find_map(|v| v.strip_prefix("LANG="))
            .unwrap_or_default()
            .to_owned();
        let text =
            async |name: &str| clean(&p.get_property::<String>(name).await.unwrap_or_default());
        Ok(Locale {
            lang,
            variables,
            keymap: text("VConsoleKeymap").await,
            x11_layout: text("X11Layout").await,
        })
    }

    /// The time zones the machine knows. A systemd that cannot list them gives none, and what
    /// is typed is only checked for its shape.
    async fn zones(&self) -> Vec<String> {
        self.zones
            .get_or_init(|| async {
                let Ok(p) = proxy(&self.connection, TIMEDATE).await else {
                    return vec![];
                };
                let zones: Vec<String> = p.call("ListTimezones", &()).await.unwrap_or_default();
                zones
                    .into_iter()
                    .filter(|z| check::timezone(z).is_ok())
                    .take(MAX_ZONES)
                    .collect()
            })
            .await
            .clone()
    }

    /// Everything, read now. It fails only when none of the three services answers.
    pub async fn snapshot(&self) -> Result<Snapshot, String> {
        let (host, time, locale) = (self.host().await, self.time().await, self.locale().await);
        if let (Err(error), Err(_), Err(_)) = (&host, &time, &locale) {
            return Err(describe(error));
        }
        Ok(Snapshot {
            host: host.ok(),
            time: time.ok(),
            locale: locale.ok(),
            zones: self.zones().await,
            declarative: self.declarative.exists(),
        })
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command) -> Result<(), String> {
        match command {
            Command::Refresh => Ok(()),
            Command::SetHostname(name) => {
                check::hostname(name).map_err(|e| e.to_string())?;
                self.call(HOSTNAME, "SetStaticHostname", &(name.as_str(), true))
                    .await?;
                // The name the kernel has follows the one in the file only if it is told to.
                self.call(HOSTNAME, "SetHostname", &(name.as_str(), true))
                    .await
            }
            Command::SetPretty(name) => {
                check::pretty_hostname(name).map_err(|e| e.to_string())?;
                self.call(HOSTNAME, "SetPrettyHostname", &(name.as_str(), true))
                    .await
            }
            Command::SetZone(zone) => {
                check::timezone(zone).map_err(|e| e.to_string())?;
                self.call(TIMEDATE, "SetTimezone", &(zone.as_str(), true))
                    .await
            }
            Command::SetNtp(on) => self.call(TIMEDATE, "SetNTP", &(*on, true)).await,
            Command::SetLanguage(lang) => self.set_language(lang).await,
            Command::SetKeymap(keymap) => {
                check::keymap(keymap).map_err(|e| e.to_string())?;
                // The console only: `convert` would also rewrite the keyboard of the graphical
                // session, which nobody asked for here.
                let args = (keymap.as_str(), "", false, true);
                self.call(LOCALE, "SetVConsoleKeyboard", &args).await
            }
        }
    }

    /// Changes `LANG` and keeps the other variables, because `SetLocale` replaces them all.
    async fn set_language(&self, lang: &str) -> Result<(), String> {
        check::locale(lang).map_err(|e| e.to_string())?;
        let current = self.locale().await.map_err(|e| describe(&e))?;
        let mut entries: Vec<String> = current
            .variables
            .into_iter()
            .filter(|v| !v.starts_with("LANG="))
            .collect();
        entries.push(format!("LANG={lang}"));
        self.call(LOCALE, "SetLocale", &(entries, true)).await
    }

    async fn call<B>(&self, place: Place, method: &str, body: &B) -> Result<(), String>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let p = proxy(&self.connection, place)
            .await
            .map_err(|e| describe(&e))?;
        p.call::<_, _, ()>(method, body)
            .await
            .map_err(|e| describe(&e))
    }
}

/// The reason systemd or polkit gave, or the name of its error when it gave none.
pub fn describe(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => message.clone(),
        zbus::Error::MethodError(name, _, _) => {
            name.rsplit('.').next().unwrap_or(name.as_str()).to_owned()
        }
        zbus::Error::FDO(e) if matches!(**e, zbus::fdo::Error::ServiceUnknown(_)) => {
            "systemd does not answer".to_owned()
        }
        // The ones of the bus itself (AccessDenied, Failed...) carry the reason apart from
        // their name, which is not for people.
        zbus::Error::FDO(e) => {
            use zbus::DBusError;
            match e.description() {
                Some(reason) if !reason.is_empty() => reason.to_owned(),
                _ => e.name().rsplit('.').next().unwrap_or_default().to_owned(),
            }
        }
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests;
