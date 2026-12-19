//! What the bulk stats of a domain say, as the raw types of `sysdeck_libvirt::wire`: the only
//! place where parameters become a size, a state or counters, so that a missing or wrong-typed
//! one is `Malformed` the same way every time.

use sysdeck_libvirt::{
    DomainUuid, HvError,
    counters::{Counters, sum},
    wire::{RawDomain, RawStats},
};

use crate::{
    domain_ref::DomainRef,
    typed_param::{Param, Value, find},
};

fn missing() -> HvError {
    HvError::Malformed("a parameter is missing or of the wrong type")
}

fn uuid_text(domain: &DomainRef) -> Result<String, HvError> {
    Ok(DomainUuid::from_bytes(domain.uuid)?.to_string())
}

fn unsigned(params: &[Param], field: &str) -> Result<u64, HvError> {
    find(params, field)
        .and_then(Value::unsigned)
        .ok_or_else(missing)
}

/// The state, the size and the two flags of a domain.
pub fn raw_domain(
    domain: &DomainRef,
    params: &[Param],
    autostart: bool,
    persistent: bool,
) -> Result<RawDomain, HvError> {
    let state = match find(params, "state.state") {
        Some(Value::Int(state)) => *state,
        _ => return Err(missing()),
    };
    Ok(RawDomain {
        uuid: uuid_text(domain)?,
        name: domain.name.clone(),
        state,
        vcpus: u32::try_from(unsigned(params, "vcpu.maximum")?)
            .map_err(|_| HvError::Malformed("too many virtual CPUs"))?,
        memory_kib: unsigned(params, "balloon.maximum")?,
        autostart,
        persistent,
    })
}

/// The counters of a domain, summed over its disks and cards.
pub fn raw_stats(domain: &DomainRef, params: &[Param]) -> Result<RawStats, HvError> {
    let entries = params.iter().map(|p| (p.field.as_str(), &p.value));
    let Counters {
        cpu_time_ns,
        balloon_kib,
        disk_read_bytes,
        disk_write_bytes,
        net_rx_bytes,
        net_tx_bytes,
    } = sum(entries, |value| value.unsigned().ok_or_else(missing))?;
    Ok(RawStats {
        uuid: uuid_text(domain)?,
        cpu_time_ns,
        balloon_kib,
        disk_read_bytes,
        disk_write_bytes,
        net_rx_bytes,
        net_tx_bytes,
    })
}

#[cfg(test)]
mod tests;
