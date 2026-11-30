//! sysdeckd: the sysdeck system service (management, information, debugging).

pub mod authorizer;
mod backend;
pub mod decode;
pub mod netlink;
pub mod polkit;
mod reader;
pub mod service;
pub mod source;
