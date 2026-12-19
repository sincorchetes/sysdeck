//! Our own client of the RPC socket of libvirtd, built in steps (`docs/design/machines.md`, step
//! 9). Step 9a is the packet framing and the XDR codec; step 9b the connection (who is at the
//! other end of the socket, the time budget of a call, the matching of replies with calls and the
//! authentication); step 9c the calls and the `Hypervisor` over them. Everything read from the
//! socket is untrusted: sizes and counts are checked before anything is allocated, and a
//! malformed packet is an `Err`, never a panic. No `unsafe`.

pub mod acl;
pub mod calls;
pub mod client_error;
pub mod connection;
pub mod console;
mod describe;
pub mod domain_ref;
pub mod error;
mod hv_error;
pub mod hypervisor;
pub mod limits;
pub mod packet;
pub mod protocol;
pub mod remote_error;
pub mod typed_param;
pub mod unix;
pub mod xdr;

pub use client_error::ClientError;
pub use connection::{Channel, Connection, Mode};
pub use domain_ref::DomainRef;
pub use error::{Error, Result};
pub use hypervisor::RpcHypervisor;
pub use packet::{Header, Kind, Packet, Status};
pub use remote_error::RemoteError;
