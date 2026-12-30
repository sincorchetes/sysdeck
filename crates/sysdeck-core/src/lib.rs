//! Shared models and D-Bus contracts for sysdeck and sysdeckd.

// What can panic or wrap is refused when the crate is built, not found when it runs (L11 of
// `docs/design/security-audit.md`): the services with privileges are built from it. The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

pub mod app_gpu;
pub mod backup_notices;
pub mod backup_watch;
pub mod backups;
pub mod bar_indicators;
pub mod bar_tray;
pub mod battery_charge;
pub mod behavior;
pub mod boot;
pub mod clipboard;
pub mod clipboard_settings;
pub mod config;
pub mod daemon;
pub mod dbus;
pub mod eap;
pub mod fan;
pub mod favorite_app;
pub mod firewall;
pub mod gpu_power;
pub mod gpu_select;
pub mod grant;
pub mod group_file;
pub mod gsm_profile;
pub mod hardening;
pub mod host;
pub mod ip_state;
pub mod keyring;
pub mod limit;
pub mod locale;
pub mod logind_dropin;
pub mod nesting;
pub mod netconf;
pub mod netfilter;
pub mod netplan;
pub mod nix;
pub mod notifications;
pub mod own_file;
pub mod pictures;
pub mod power_profile;
pub mod power_saving;
pub mod printing_service;
pub mod printing_settings;
pub mod process_wire;
pub mod rates;
pub mod repository;
pub mod secrets;
pub mod security;
pub mod session_power;
pub mod shown;
pub mod sysctl;
pub mod system_settings;
pub mod systemd_time;
pub mod terminal;
pub mod typed;
pub mod ufw;
pub mod unit_file;
pub mod units;
pub mod usage;
pub mod user_profile;
mod variant;
pub mod vpn_import;
pub mod vpn_options;
pub mod vpn_plugins;
pub mod wallpaper;
pub mod wifi_settings;
pub mod wire;
pub mod wired_settings;
pub mod zfs;
