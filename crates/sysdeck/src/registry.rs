//! The panels this build of sysdeck was compiled with, in sidebar order.

use sysdeck_core::config::Config;
use sysdeck_panel::PanelView;

use crate::startup::Startup;

/// The panels with what they do when the user chose nothing.
pub fn panels() -> Vec<Box<dyn PanelView>> {
    panels_with(&Config::default())
}

/// The panels, with what the user chose for those that have something to choose.
#[cfg_attr(not(feature = "terminal"), allow(unused_variables))]
pub fn panels_with(config: &Config) -> Vec<Box<dyn PanelView>> {
    Vec::from([
        #[cfg(feature = "bluetooth")]
        sysdeck_bluetooth::panel(),
        #[cfg(feature = "wifi")]
        sysdeck_wifi::panel(),
        #[cfg(feature = "ethernet")]
        sysdeck_ethernet::panel(),
        #[cfg(feature = "virtual")]
        sysdeck_virtual::panel(),
        #[cfg(feature = "mobile")]
        sysdeck_mobile::panel(),
        #[cfg(feature = "vpn")]
        sysdeck_vpn::panel(),
        #[cfg(feature = "networkd")]
        sysdeck_networkd::panel(),
        #[cfg(feature = "dns")]
        sysdeck_dns::panel(),
        #[cfg(feature = "audio")]
        sysdeck_audio::panel(),
        #[cfg(feature = "firewall")]
        sysdeck_firewall::panel(),
        #[cfg(feature = "tasks")]
        sysdeck_tasks::panel(),
        #[cfg(feature = "power")]
        sysdeck_power::panel(),
        #[cfg(feature = "session")]
        sysdeck_session::panel(),
        #[cfg(feature = "display")]
        sysdeck_display::panel(),
        #[cfg(feature = "sensors")]
        sysdeck_sensors::panel(),
        #[cfg(feature = "services")]
        sysdeck_services::panel(),
        #[cfg(feature = "security")]
        sysdeck_security::panel(),
        #[cfg(feature = "sysctl")]
        sysdeck_sysctl::panel(),
        #[cfg(feature = "logs")]
        sysdeck_logs::panel(),
        #[cfg(feature = "system")]
        sysdeck_system::panel(),
        #[cfg(feature = "boot")]
        sysdeck_boot::panel(),
        #[cfg(feature = "users")]
        sysdeck_users::panel(),
        #[cfg(feature = "sshkeys")]
        sysdeck_sshkeys::panel(),
        #[cfg(feature = "keyring")]
        sysdeck_keyring::panel(),
        #[cfg(feature = "clipboard")]
        sysdeck_clipboard_view::panel(),
        #[cfg(feature = "disks")]
        sysdeck_disks::panel(),
        #[cfg(feature = "volumes")]
        sysdeck_volumes::panel(),
        #[cfg(feature = "usb")]
        sysdeck_usb::panel(),
        #[cfg(feature = "printing")]
        sysdeck_printing::panel(),
        #[cfg(feature = "machines")]
        sysdeck_machines::panel(),
        #[cfg(feature = "backups")]
        sysdeck_backups::panel(),
        #[cfg(feature = "firmware")]
        sysdeck_firmware::panel(),
        #[cfg(feature = "containers")]
        sysdeck_containers::panel(),
        #[cfg(feature = "apps")]
        sysdeck_apps::panel(),
        #[cfg(feature = "mime")]
        sysdeck_mime::panel(),
        #[cfg(feature = "sysinfo")]
        sysdeck_sysinfo::panel(),
        #[cfg(feature = "updates")]
        sysdeck_updates::panel(),
        #[cfg(feature = "packages")]
        sysdeck_packages::panel(),
        #[cfg(feature = "files")]
        sysdeck_files::panel(),
        #[cfg(feature = "finder")]
        sysdeck_finder::panel(),
        #[cfg(feature = "calc")]
        sysdeck_calc::panel(),
        #[cfg(feature = "terminal")]
        sysdeck_terminal::panel_with(config.terminal.scrollback()),
    ])
}

/// Adds the Settings panel at the end of the list. It is always on, and knows every module of
/// this build (`all`: id and title, those that are off too) and what the file says.
#[cfg(feature = "settings")]
pub fn add_settings(
    panels: &mut Vec<Box<dyn PanelView>>,
    all: Vec<(String, String)>,
    startup: &Startup,
) {
    panels.push(sysdeck_settings::panel(sysdeck_settings::Setup {
        modules: all
            .into_iter()
            .map(|(id, title)| sysdeck_settings::Module { id, title })
            .collect(),
        config: startup.config.clone(),
        store: startup.store.clone(),
        problem: startup.problem.clone(),
    }));
}

/// A build without the Settings panel has nothing to add.
#[cfg(not(feature = "settings"))]
pub fn add_settings(_: &mut Vec<Box<dyn PanelView>>, _: Vec<(String, String)>, _: &Startup) {}
#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn panel_ids_are_unique() {
        let panels = panels();
        let ids: HashSet<_> = panels.iter().map(|p| p.id()).collect();
        assert_eq!(ids.len(), panels.len());
    }

    #[test]
    fn icons_are_single_distinct_glyphs() {
        let panels = panels();
        let icons: HashSet<_> = panels.iter().map(|p| p.icon()).collect();
        assert_eq!(icons.len(), panels.len());
        assert!(icons.iter().all(|i| i.chars().count() == 1));
    }

    #[cfg(all(
        feature = "bluetooth",
        feature = "wifi",
        feature = "ethernet",
        feature = "virtual",
        feature = "mobile",
        feature = "vpn",
        feature = "networkd",
        feature = "dns",
        feature = "audio",
        feature = "firewall",
        feature = "tasks",
        feature = "power",
        feature = "session",
        feature = "display",
        feature = "sensors",
        feature = "services",
        feature = "security",
        feature = "sysctl",
        feature = "logs",
        feature = "system",
        feature = "boot",
        feature = "users",
        feature = "sshkeys",
        feature = "keyring",
        feature = "clipboard",
        feature = "disks",
        feature = "volumes",
        feature = "usb",
        feature = "printing",
        feature = "machines",
        feature = "backups",
        feature = "firmware",
        feature = "containers",
        feature = "apps",
        feature = "mime",
        feature = "sysinfo",
        feature = "updates",
        feature = "packages",
        feature = "files",
        feature = "finder",
        feature = "calc",
        feature = "terminal"
    ))]
    #[test]
    fn the_full_build_lists_the_panels_in_order() {
        let titles: Vec<_> = panels().iter().map(|p| p.title().into_owned()).collect();
        assert_eq!(
            titles,
            [
                "Bluetooth",
                "WiFi",
                "Ethernet",
                "Virtual",
                "Mobile",
                "VPN",
                "Networkd",
                "DNS",
                "Audio",
                "Firewall",
                "Tasks",
                "Power",
                "Session",
                "Display",
                "Sensors",
                "Services",
                "Security",
                "Kernel",
                "Logs",
                "System",
                "Boot",
                "Users",
                "SSH keys",
                "Keyring",
                "Clipboard",
                "Disks",
                "Volumes",
                "USB",
                "Printing",
                "Machines",
                "Backups",
                "Firmware",
                "Containers",
                "Apps",
                "MIME types",
                "Sysinfo",
                "Updates",
                "Packages",
                "Files",
                "Finder",
                "Calculator",
                "Terminal"
            ]
        );
    }

    #[cfg(not(any(
        feature = "bluetooth",
        feature = "wifi",
        feature = "ethernet",
        feature = "virtual",
        feature = "mobile",
        feature = "vpn",
        feature = "networkd",
        feature = "dns",
        feature = "audio",
        feature = "firewall",
        feature = "tasks",
        feature = "power",
        feature = "session",
        feature = "display",
        feature = "sensors",
        feature = "services",
        feature = "security",
        feature = "sysctl",
        feature = "logs",
        feature = "system",
        feature = "boot",
        feature = "users",
        feature = "sshkeys",
        feature = "keyring",
        feature = "clipboard",
        feature = "disks",
        feature = "volumes",
        feature = "usb",
        feature = "printing",
        feature = "machines",
        feature = "backups",
        feature = "firmware",
        feature = "containers",
        feature = "apps",
        feature = "mime",
        feature = "sysinfo",
        feature = "updates",
        feature = "packages",
        feature = "files",
        feature = "finder",
        feature = "calc",
        feature = "terminal"
    )))]
    #[test]
    fn a_build_without_panels_has_none() {
        assert!(panels().is_empty());
    }
}
