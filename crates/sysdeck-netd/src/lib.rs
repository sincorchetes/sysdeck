//! The service that changes netplan's configuration. It holds no capability: it edits the YAML,
//! has systemd and `networkd` apply it, and puts it back unless the change is confirmed.

pub mod apply;
pub mod files;
pub mod ip;
pub mod service;
pub mod trial;
pub mod yaml;
