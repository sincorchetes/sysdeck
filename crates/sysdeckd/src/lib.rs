//! sysdeckd: the sysdeck system service (management, information, debugging).

mod backend;
pub mod decode;
pub mod netlink;
pub mod process_service;
pub mod processes;
mod reader;
pub mod service;
pub mod source;
