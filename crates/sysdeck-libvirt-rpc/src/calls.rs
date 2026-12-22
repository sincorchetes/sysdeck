//! The typed calls of the reads (step 9c-1). Each one builds its arguments with the bounded
//! writer, makes one call and reads the reply with the bounded reader, so what the daemon says is
//! checked here once and the caller gets values, not bytes.

mod console;
mod guest;
mod lifecycle;

use std::collections::HashSet;

use crate::{
    client_error::ClientError,
    connection::{Channel, Connection},
    domain_ref::{self, DomainRef},
    protocol::read,
    typed_param::{self, Param},
    xdr::{Reader, Writer},
};

/// A domain and the parameters the bulk stats gave for it.
pub type Record = (DomainRef, Vec<Param>);

impl<C: Channel> Connection<C> {
    /// The domains the flags select, at most `most`: a list that is longer is an error, and
    /// nothing is read past its count.
    pub fn list_all_domains(
        &mut self,
        flags: u32,
        most: usize,
    ) -> Result<Vec<DomainRef>, ClientError> {
        let mut args = Writer::new();
        args.i32(1).u32(flags);
        let reply = self.call(read::CONNECT_LIST_ALL_DOMAINS, &args.into_bytes())?;
        let mut reader = Reader::new(&reply);
        let count = reader.count("domains", most, domain_ref::LEAST_BYTES)?;
        let domains = (0..count)
            .map(|_| DomainRef::read(&mut reader))
            .collect::<Result<Vec<_>, _>>()?;
        reader.u32()?;
        reader.finish()?;
        Ok(domains)
    }

    /// The domains the flags select, as a set of uuids.
    pub fn uuids_of(&mut self, flags: u32, most: usize) -> Result<HashSet<[u8; 16]>, ClientError> {
        Ok(self
            .list_all_domains(flags, most)?
            .into_iter()
            .map(|domain| domain.uuid)
            .collect())
    }

    /// The domain with this uuid: never one found by a name.
    pub fn lookup_domain(&mut self, uuid: [u8; 16]) -> Result<DomainRef, ClientError> {
        let mut args = Writer::new();
        args.fixed(&uuid);
        let reply = self.call(read::DOMAIN_LOOKUP_BY_UUID, &args.into_bytes())?;
        let mut reader = Reader::new(&reply);
        let domain = DomainRef::read(&mut reader)?;
        reader.finish()?;
        // An answer about another domain must never be acted on.
        if domain.uuid != uuid {
            return Err(ClientError::Unexpected("a domain with another uuid"));
        }
        Ok(domain)
    }

    /// The XML of a domain, as bytes: whether it is text is for the caller to say. At most
    /// `most` bytes.
    pub fn domain_xml(
        &mut self,
        domain: &DomainRef,
        flags: u32,
        most: usize,
    ) -> Result<Vec<u8>, ClientError> {
        let mut args = Writer::new();
        domain.write(&mut args)?;
        args.u32(flags);
        let reply = self.call(read::DOMAIN_GET_XML_DESC, &args.into_bytes())?;
        let mut reader = Reader::new(&reply);
        let xml = reader.opaque("the XML of a domain", most)?.to_vec();
        reader.finish()?;
        Ok(xml)
    }

    pub fn domain_autostart(&mut self, domain: &DomainRef) -> Result<bool, ClientError> {
        self.flag_of(read::DOMAIN_GET_AUTOSTART, domain)
    }

    pub fn domain_persistent(&mut self, domain: &DomainRef) -> Result<bool, ClientError> {
        self.flag_of(read::DOMAIN_IS_PERSISTENT, domain)
    }

    fn flag_of(&mut self, procedure: i32, domain: &DomainRef) -> Result<bool, ClientError> {
        let mut args = Writer::new();
        domain.write(&mut args)?;
        let reply = self.call(procedure, &args.into_bytes())?;
        let mut reader = Reader::new(&reply);
        let flag = reader.bool()?;
        reader.finish()?;
        Ok(flag)
    }

    /// The bulk stats of `domains`, or of every domain the flags select when the list is empty:
    /// one call, at most `most` records.
    pub fn domain_stats(
        &mut self,
        domains: &[DomainRef],
        stats: u32,
        flags: u32,
        most: usize,
    ) -> Result<Vec<Record>, ClientError> {
        let mut args = Writer::new();
        args.u32(u32::try_from(domains.len()).unwrap_or(u32::MAX));
        for domain in domains {
            domain.write(&mut args)?;
        }
        args.u32(stats).u32(flags);
        let reply = self.call(read::CONNECT_GET_ALL_DOMAIN_STATS, &args.into_bytes())?;
        let mut reader = Reader::new(&reply);
        let count = reader.count("domains", most, domain_ref::LEAST_BYTES + 4)?;
        let records = (0..count)
            .map(|_| {
                Ok((
                    DomainRef::read(&mut reader)?,
                    typed_param::read_list(&mut reader)?,
                ))
            })
            .collect::<Result<Vec<_>, ClientError>>()?;
        reader.finish()?;
        Ok(records)
    }
}
