//! sysdeckd: the sysdeck system service (management, information, debugging).

pub mod authorizer;
mod backend;
pub mod decode;
pub mod netlink;
pub mod polkit;
pub mod process_service;
pub mod processes;
mod reader;
pub mod service;
pub mod source;
