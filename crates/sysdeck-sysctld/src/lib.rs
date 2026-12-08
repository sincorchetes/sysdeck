//! The service that writes the one `sysctl.d` file of sysdeck. It holds no capability and
//! applies nothing: `systemd-sysctl` does.

pub mod file;
pub mod service;
