//! The call that opens a serial console. After its answer the same connection carries the
//! stream of the console and nothing else, so the connection is given up (`into_parts`) and the
//! console takes it over (`crate::console`).

use crate::{
    client_error::ClientError,
    connection::{Channel, Connection},
    domain_ref::DomainRef,
    protocol::write,
    xdr::{Reader, Writer},
};

impl<C: Channel> Connection<C> {
    /// Asks for the first serial console of the domain, without taking it from whoever has it
    /// (flags 0: `FORCE` is never sent). The answer is empty; what follows is the stream.
    pub fn open_console(&mut self, domain: &DomainRef) -> Result<(), ClientError> {
        let mut args = Writer::new();
        domain.write(&mut args)?;
        args.bool(false).u32(0);
        let reply = self.call(write::DOMAIN_OPEN_CONSOLE, &args.into_bytes())?;
        Ok(Reader::new(&reply).finish()?)
    }
}
