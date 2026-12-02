//! The panels this build of sysdeck was compiled with, in sidebar order.

use sysdeck_panel::PanelView;

pub fn panels() -> Vec<Box<dyn PanelView>> {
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
        #[cfg(feature = "audio")]
        sysdeck_audio::panel(),
        #[cfg(feature = "firewall")]
        sysdeck_firewall::panel(),
        #[cfg(feature = "tasks")]
        sysdeck_tasks::panel(),
        #[cfg(feature = "files")]
        sysdeck_files::panel(),
        #[cfg(feature = "terminal")]
        sysdeck_terminal::panel(),
    ])
}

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
        feature = "audio",
        feature = "firewall",
        feature = "tasks",
        feature = "files",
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
                "Audio",
                "Firewall",
                "Tasks",
                "Files",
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
        feature = "audio",
        feature = "firewall",
        feature = "tasks",
        feature = "files",
        feature = "terminal"
    )))]
    #[test]
    fn a_build_without_panels_has_none() {
        assert!(panels().is_empty());
    }
}
