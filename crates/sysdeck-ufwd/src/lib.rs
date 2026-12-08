//! Managing ufw's rules, in two programs. `sysdeck-ufwd` is on D-Bus, holds no privilege and
//! decides who may ask; `sysdeck-ufw-run` runs ufw as root and cannot reach D-Bus or systemd.

pub mod runner;
pub mod service;
pub mod worker;
