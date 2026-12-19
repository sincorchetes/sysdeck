//! XDR (RFC 4506), the part libvirt uses: big-endian words, values padded to four bytes, counted
//! arrays. The reader hands out slices of its input, so a declared length never allocates.

mod reader;
mod writer;

pub use reader::Reader;
pub use writer::Writer;

#[cfg(test)]
mod tests;
