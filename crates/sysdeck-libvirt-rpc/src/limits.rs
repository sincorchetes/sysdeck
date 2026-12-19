//! The bounds on everything that comes from the socket. They are checked before anything is
//! allocated (`docs/design/machines.md`, step 9a).

/// One whole packet, the length word included. libvirt itself allows 32 MiB; the panel never
/// asks for a reply that large (500 domains, one XML of 1 MiB), so ours is lower on purpose and
/// a larger reply is an error here, not an allocation.
pub const MAX_PACKET_BYTES: usize = 4 << 20;
/// The length word that opens every packet.
pub const LENGTH_BYTES: usize = 4;
/// The header that follows it: six words.
pub const HEADER_BYTES: usize = 24;
