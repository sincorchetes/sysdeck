//! Freezing and thawing the file systems of a guest through its agent (step 11 of the backups).
//!
//! The client sends **no mount points and no flags**: libvirt then freezes every file system of the
//! guest, and its thaw refuses a list of mount points anyway. So no string of ours reaches the guest
//! agent, and the one permission asked is `domain:fs_freeze`, for both calls.

use crate::{
    client_error::ClientError,
    connection::{Channel, Connection},
    domain_ref::DomainRef,
    error::Error,
    protocol::guest,
    xdr::Reader,
};

impl<C: Channel> Connection<C> {
    /// Freezes the file systems of a running guest; gives how many were frozen.
    pub fn freeze_domain(&mut self, domain: &DomainRef) -> Result<u32, ClientError> {
        self.filesystems(guest::DOMAIN_FSFREEZE, domain)
    }

    /// Thaws them; gives how many were thawed.
    pub fn thaw_domain(&mut self, domain: &DomainRef) -> Result<u32, ClientError> {
        self.filesystems(guest::DOMAIN_FSTHAW, domain)
    }

    /// The two calls are the same on the wire: the domain, an empty list of mount points, flags 0,
    /// and an `int` that counts file systems. A count below zero or bytes after it are a daemon
    /// that does not say what it should.
    fn filesystems(&mut self, procedure: i32, domain: &DomainRef) -> Result<u32, ClientError> {
        let reply = self.change(procedure, domain, |args| {
            args.u32(0);
            args.u32(0);
        })?;
        let mut reader = Reader::new(&reply);
        let count = reader.i32()?;
        reader.finish()?;
        u32::try_from(count).map_err(|_| {
            ClientError::Codec(Error::Negative {
                what: "the count of file systems",
            })
        })
    }
}
