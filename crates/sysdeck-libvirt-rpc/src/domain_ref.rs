//! `remote_nonnull_domain`: how every call names a domain. The name travels too, but the uuid is
//! the key (`docs/design/machines.md`, "Names are keys, not trust").

use crate::{
    error::Result,
    xdr::{Reader, Writer},
};

const MAX_NAME_BYTES: usize = 1024;
/// The least a domain takes on the wire: the length of the name, the uuid and the id.
pub const LEAST_BYTES: usize = 4 + 16 + 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainRef {
    pub name: String,
    pub uuid: [u8; 16],
    /// The id of a running domain, -1 for one that is not.
    pub id: i32,
}

impl DomainRef {
    pub fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            name: reader.string("domain name", MAX_NAME_BYTES)?.to_owned(),
            uuid: reader.fixed::<16>()?,
            id: reader.i32()?,
        })
    }

    pub fn write(&self, out: &mut Writer) -> Result<()> {
        out.string("domain name", &self.name, MAX_NAME_BYTES)?
            .fixed(&self.uuid)
            .i32(self.id);
        Ok(())
    }
}
