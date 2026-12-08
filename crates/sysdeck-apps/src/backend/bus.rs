//! Live session-bus + XDG `.desktop` + `config.toml` implementation of `Apps`.
//!
//! Launches graphical programs exclusively via `org.freedesktop.systemd1.Manager.StartTransientUnit`
//! on the user session bus (`app.slice`, structured `ExecStart` `a(sasb)` argv, zero `Command::new`
//! fork, zero `/bin/sh -c`).

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use futures_util::future::BoxFuture;
use sysdeck_core::{
    config::Store,
    favorite_app::{SaveAppError, valid_arg, valid_program},
};
use tokio::sync::OnceCell;
use zbus::{Connection, OwnedObjectPath, Proxy, Variant};

use super::{Action, Apps, Outcome, Trouble};
use crate::{
    desktop::{default_application_dirs, resolve_executable, scan_dirs, system_path_dirs},
    model::{
        MAX_RUNNING_UNITS, RunningUnit, Snapshot, UNIT_PREFIX, clean, unit_slug,
        valid_transient_unit_name,
    },
};

pub(super) const SERVICE: &str = "org.freedesktop.systemd1";
pub(super) const PATH: &str = "/org/freedesktop/systemd1";
pub(super) const IFACE: &str = "org.freedesktop.systemd1.Manager";

type ListedRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

pub struct SessionApps {
    connection: OnceCell<Connection>,
    store: Option<Store>,
    app_dirs: Vec<PathBuf>,
    path_dirs: Vec<PathBuf>,
    seq: AtomicU64,
}

impl Default for SessionApps {
    fn default() -> Self {
        Self {
            connection: OnceCell::new(),
            store: Store::of_user(),
            app_dirs: default_application_dirs(),
            path_dirs: system_path_dirs(),
            seq: AtomicU64::new(1),
        }
    }
}

impl SessionApps {
    #[cfg(test)]
    pub fn over(
        connection: Connection,
        store: Store,
        app_dirs: Vec<PathBuf>,
        path_dirs: Vec<PathBuf>,
    ) -> Self {
        let cell = OnceCell::new();
        let _ = cell.set(connection);
        Self {
            connection: cell,
            store: Some(store),
            app_dirs,
            path_dirs,
            seq: AtomicU64::new(1),
        }
    }

    async fn proxy(&self) -> Result<Proxy<'_>, Trouble> {
        let conn = self
            .connection
            .get_or_try_init(Connection::session)
            .await
            .map_err(|_| Trouble::NoSessionBus)?;
        Proxy::new(conn, SERVICE, PATH, IFACE)
            .await
            .map_err(trouble)
    }

    async fn list_running(&self) -> Result<Vec<RunningUnit>, Trouble> {
        let rows: Vec<ListedRow> = self
            .proxy()
            .await?
            .call("ListUnits", &())
            .await
            .map_err(trouble)?;
        let mut units: Vec<RunningUnit> = rows
            .into_iter()
            .filter(|r| r.0.starts_with(UNIT_PREFIX) && r.0.ends_with(".service"))
            .take(MAX_RUNNING_UNITS)
            .map(|r| RunningUnit {
                unit: clean(&r.0),
                description: clean(&r.1),
                active_state: clean(&r.3),
                sub_state: clean(&r.4),
            })
            .collect();
        units.sort_by(|a, b| a.unit.cmp(&b.unit));
        Ok(units)
    }

    async fn start_transient(
        &self,
        name: String,
        program: String,
        args: Vec<String>,
    ) -> Result<Outcome, Trouble> {
        if !valid_program(&program) || args.len() > 16 || !args.iter().all(|a| valid_arg(a)) {
            return Err(Trouble::Other(
                "refused malformed executable or arguments".into(),
            ));
        }
        let search = self.path_dirs.clone();
        let prog_cl = program.clone();
        let abs_bin = tokio::task::spawn_blocking(move || resolve_executable(&prog_cl, &search))
            .await
            .map_err(|e| Trouble::Other(clean(&e.to_string())))?
            .map_err(|e| Trouble::Other(clean(&e)))?;

        let n = self.seq.fetch_add(1, Ordering::Relaxed);
        let unit = format!(
            "{UNIT_PREFIX}{}-{}-{n}.service",
            unit_slug(&name),
            std::process::id()
        );
        let desc = clean(&name);
        let mut argv: Vec<&str> = Vec::with_capacity(1 + args.len());
        argv.push(abs_bin.as_str());
        for a in &args {
            argv.push(a.as_str());
        }
        let props: Vec<(&str, Variant<'_>)> = vec![
            ("Description", Variant::from(desc.as_str())),
            ("Slice", Variant::from("app.slice")),
            ("CollectMode", Variant::from("inactive-or-failed")),
            (
                "ExecStart",
                Variant::from(vec![(abs_bin.as_str(), argv, false)]),
            ),
        ];
        let aux: Vec<(&str, Vec<(&str, Variant<'_>)>)> = Vec::new();
        let _: OwnedObjectPath = self
            .proxy()
            .await?
            .call("StartTransientUnit", &(unit.as_str(), "fail", props, aux))
            .await
            .map_err(trouble)?;
        Ok(Outcome::Launched(unit))
    }

    async fn mutate_store<F, T>(&self, op: F) -> Result<T, Trouble>
    where
        F: FnOnce(&Store) -> Result<T, String> + Send + 'static,
        T: Send + 'static,
    {
        let store = self
            .store
            .clone()
            .ok_or_else(|| Trouble::Other("cannot determine user config.toml path".into()))?;
        tokio::task::spawn_blocking(move || op(&store))
            .await
            .map_err(|e| Trouble::Other(clean(&e.to_string())))?
            .map_err(|e| Trouble::Other(clean(&e)))
    }
}

impl Apps for SessionApps {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(async move {
            let running = self.list_running().await.unwrap_or_default();
            let store = self.store.clone();
            let dirs = self.app_dirs.clone();
            let locale = rust_i18n::locale().to_string();
            let (custom_favorites, pinned_ids, catalog) = tokio::task::spawn_blocking(move || {
                let cfg = store.map(|s| s.load().config).unwrap_or_default();
                let catalog = scan_dirs(&dirs, &locale);
                (cfg.favorite_apps, cfg.pinned_apps, catalog)
            })
            .await
            .map_err(|e| Trouble::Other(clean(&e.to_string())))?;
            Ok(Snapshot {
                running,
                custom_favorites,
                pinned_ids,
                catalog,
            })
        })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<Outcome, Trouble>> {
        Box::pin(async move {
            match action {
                Action::LaunchTransient {
                    name,
                    program,
                    args,
                } => self.start_transient(name, program, args).await,
                Action::StopUnit(unit) => {
                    if !valid_transient_unit_name(&unit) {
                        return Err(Trouble::Other(
                            "refused to stop non-app-sysdeck unit".into(),
                        ));
                    }
                    let _: OwnedObjectPath = self
                        .proxy()
                        .await?
                        .call("StopUnit", &(unit.as_str(), "replace"))
                        .await
                        .map_err(trouble)?;
                    Ok(Outcome::Done)
                }
                Action::ResetFailed(unit) => {
                    if !valid_transient_unit_name(&unit) {
                        return Err(Trouble::Other(
                            "refused to reset non-app-sysdeck unit".into(),
                        ));
                    }
                    self.proxy()
                        .await?
                        .call::<_, _, ()>("ResetFailedUnit", &(unit.as_str(),))
                        .await
                        .map_err(trouble)?;
                    Ok(Outcome::Done)
                }
                Action::TogglePin { desktop_id, name } => {
                    let on = self
                        .mutate_store(move |store| {
                            let mut state = false;
                            store
                                .update(|cfg| state = cfg.toggle_pinned_app(&desktop_id))
                                .map_err(|e| e.to_string())?;
                            Ok(state)
                        })
                        .await?;
                    Ok(Outcome::Pinned { name, on })
                }
                Action::SaveFavorite { replacing, app } => {
                    self.mutate_store(move |store| {
                        let mut err = None;
                        store
                            .update(|cfg| {
                                err = cfg.save_favorite_app(replacing.as_deref(), app).err();
                            })
                            .map_err(|e| e.to_string())?;
                        match err {
                            None => Ok(Outcome::Done),
                            Some(SaveAppError::Taken) => {
                                Err("another favorite already has that name".into())
                            }
                            Some(SaveAppError::Full) => {
                                Err("maximum number of custom favorites reached".into())
                            }
                            Some(SaveAppError::Invalid(_)) => {
                                Err("invalid favorite application fields".into())
                            }
                        }
                    })
                    .await
                }
                Action::DeleteFavorite(name) => {
                    self.mutate_store(move |store| {
                        store
                            .update(|cfg| cfg.delete_favorite_app(&name))
                            .map_err(|e| e.to_string())?;
                        Ok(Outcome::Done)
                    })
                    .await
                }
            }
        })
    }
}

fn trouble(error: zbus::Error) -> Trouble {
    match error {
        zbus::Error::MethodError(_, Some(msg), _) if !msg.is_empty() => Trouble::Other(clean(&msg)),
        other => {
            let text = other.to_string();
            let words = text.split_once(": ").map_or(text.as_str(), |(_, r)| r);
            Trouble::Other(clean(words))
        }
    }
}
