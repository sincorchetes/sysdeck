//! The calls that change a machine (step 9c-2). Each one acts on a domain that was looked up by
//! its uuid a moment before; the flags are always 0, so the variants that go through the guest
//! agent (which libvirt checks with one more permission) are never asked for.

use crate::{
    client_error::ClientError,
    connection::{Channel, Connection},
    domain_ref::DomainRef,
    protocol::write,
    xdr::{Reader, Writer},
};

impl<C: Channel> Connection<C> {
    /// Starts a machine that is shut off.
    pub fn start_domain(&mut self, domain: &DomainRef) -> Result<(), ClientError> {
        let reply = self.change(write::DOMAIN_CREATE_WITH_FLAGS, domain, |args| {
            args.u32(0);
        })?;
        let mut reader = Reader::new(&reply);
        DomainRef::read(&mut reader)?;
        Ok(reader.finish()?)
    }

    /// Asks the guest to shut down.
    pub fn shutdown_domain(&mut self, domain: &DomainRef) -> Result<(), ClientError> {
        self.done(write::DOMAIN_SHUTDOWN_FLAGS, domain, |args| {
            args.u32(0);
        })
    }

    /// Cuts the power: the guest is not asked.
    pub fn destroy_domain(&mut self, domain: &DomainRef) -> Result<(), ClientError> {
        self.done(write::DOMAIN_DESTROY_FLAGS, domain, |args| {
            args.u32(0);
        })
    }

    pub fn reboot_domain(&mut self, domain: &DomainRef) -> Result<(), ClientError> {
        self.done(write::DOMAIN_REBOOT, domain, |args| {
            args.u32(0);
        })
    }

    pub fn suspend_domain(&mut self, domain: &DomainRef) -> Result<(), ClientError> {
        self.done(write::DOMAIN_SUSPEND, domain, |_| {})
    }

    pub fn resume_domain(&mut self, domain: &DomainRef) -> Result<(), ClientError> {
        self.done(write::DOMAIN_RESUME, domain, |_| {})
    }

    pub fn set_autostart(&mut self, domain: &DomainRef, on: bool) -> Result<(), ClientError> {
        self.done(write::DOMAIN_SET_AUTOSTART, domain, |args| {
            args.bool(on);
        })
    }

    /// A call whose answer is nothing: anything in it is a daemon that does not say what it should.
    fn done(
        &mut self,
        procedure: i32,
        domain: &DomainRef,
        more: impl FnOnce(&mut Writer),
    ) -> Result<(), ClientError> {
        let reply = self.change(procedure, domain, more)?;
        Ok(Reader::new(&reply).finish()?)
    }

    pub(super) fn change(
        &mut self,
        procedure: i32,
        domain: &DomainRef,
        more: impl FnOnce(&mut Writer),
    ) -> Result<Vec<u8>, ClientError> {
        let mut args = Writer::new();
        domain.write(&mut args)?;
        more(&mut args);
        self.call(procedure, &args.into_bytes())
    }
}
