//! Our own client of the RPC socket of libvirtd, built in steps (`docs/design/machines.md`, step
//! 9). This is step 9a: the packet framing and the XDR codec. Everything read from the socket is
//! untrusted: sizes and counts are checked before anything is allocated, and a malformed packet
//! is an `Err`, never a panic. No dependencies and no `unsafe`.

pub mod error;
pub mod limits;
pub mod packet;
pub mod xdr;

pub use error::{Error, Result};
pub use packet::{Header, Kind, Packet, Status};
