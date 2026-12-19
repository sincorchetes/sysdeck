//! The bounds on everything that comes from the socket. They are checked before anything is
//! allocated (`docs/design/machines.md`, step 9a).

/// One whole packet, the length word included. It is the limit of libvirt itself.
pub const MAX_PACKET_BYTES: usize = 4 << 20;
/// The length word that opens every packet.
pub const LENGTH_BYTES: usize = 4;
/// The header that follows it: six words.
pub const HEADER_BYTES: usize = 24;
