//! Adding a VPN of an installed plugin.
//!
//! The plugins are the ones that announce themselves to NetworkManager with a `.name` file.
//! The new profile starts from a VPN of the same plugin that is already saved, if there is
//! one (so the options its plugin uses come from NetworkManager itself), or else from the
//! few options that are certain; the panel then opens the options for the user to fill in.

use std::path::{Path, PathBuf};

use sysdeck_core::{
    vpn_options,
    vpn_plugins::{self, MAX_FILE, Plugin},
};

use super::*;
use crate::model::{Kind, Vpn};

/// The plugin a saved VPN belongs to, by the name its service ends with.
fn plugin_of(vpn: &Vpn) -> Option<&str> {
    match &vpn.kind {
        Kind::OpenVpn => Some("openvpn"),
        Kind::Other(name) => Some(name),
        Kind::WireGuard => None,
    }
}

/// The plugin a `.name` file in `dir` describes, if the file is a small regular one.
async fn read_plugin(path: &Path) -> Option<Plugin> {
    let info = tokio::fs::metadata(path).await.ok()?;
    if !info.is_file() || info.len() > MAX_FILE {
        return None;
    }
    let text = tokio::fs::read_to_string(path).await.ok()?;
    vpn_plugins::parse_name_file(&text)
}

/// The plugins announced in these directories, ordered and without repeats.
pub(super) async fn plugins_in(dirs: &[PathBuf]) -> Vec<Plugin> {
    let mut found = Vec::new();
    for dir in dirs {
        let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "name")
                && found.len() < vpn_plugins::MAX_PLUGINS * 4
                && let Some(plugin) = read_plugin(&path).await
            {
                found.push(plugin);
            }
        }
    }
    vpn_plugins::arrange(found)
}

impl NetworkManager {
    /// The VPN plugins that are installed.
    pub(super) async fn plugins(&self) -> Vec<Plugin> {
        let dirs: Vec<PathBuf> = vpn_plugins::DIRECTORIES.iter().map(PathBuf::from).collect();
        plugins_in(&dirs).await
    }

    /// The options a new VPN of `plugin` starts with: those of a saved one of the same
    /// plugin, if there is one, else the few that are certain.
    pub(super) async fn starting_options(
        &self,
        plugin: &Plugin,
        saved: &[Vpn],
    ) -> Vec<(String, String)> {
        let template = saved
            .iter()
            .find(|vpn| plugin_of(vpn) == Some(plugin.name.as_str()));
        if let Some(template) = template
            && let Ok(options) = vpn_options::read(&self.connection, &template.profile).await
        {
            return options;
        }
        vpn_plugins::starting_options(&plugin.service)
    }

    /// Saves a new VPN named `name` of the plugin with this service. NetworkManager asks
    /// polkit whether the user may. The plugin must be one that is installed now, and a VPN
    /// with the name of one that exists is not made twice.
    pub(super) async fn create(&self, service: &str, name: &str) -> Result<Report, String> {
        self.create_among(&self.plugins().await, service, name)
            .await
    }

    pub(super) async fn create_among(
        &self,
        installed: &[Plugin],
        service: &str,
        name: &str,
    ) -> Result<Report, String> {
        let plugin = installed
            .iter()
            .find(|plugin| plugin.service == service)
            .ok_or_else(|| rust_i18n::t!("add_no_plugin").into_owned())?;
        let name = name.trim();
        let known = self
            .snapshot()
            .await
            .map_err(|_| rust_i18n::t!("unavailable").into_owned())?;
        if known.vpns.iter().any(|vpn| vpn.name == name) {
            return Err(rust_i18n::t!("import_exists", name = name).into_owned());
        }
        let options = self.starting_options(plugin, &known.vpns).await;
        let settings = vpn_plugins::new_profile(name, service, &options)
            .ok_or_else(|| rust_i18n::t!("add_bad_name").into_owned())?;
        let added: OwnedObjectPath = self
            .proxy(SETTINGS_PATH, SETTINGS)
            .await
            .map_err(|e| describe(&e))?
            .call("AddConnection", &(settings,))
            .await
            .map_err(|e| describe(&e))?;
        Ok(Report {
            profile: added.to_string(),
            name: name.to_owned(),
            ignored: vec![],
        })
    }
}
