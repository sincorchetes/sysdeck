//! The freeze and the thaw of a guest, in the fake daemon: each is recorded as the `Call` of the
//! contract and applied to the world the way libvirt's `FSFreeze` does (libvirt 12.8.0).

use sysdeck_libvirt::{Call, DomainUuid, GuestFault, HvError};
use sysdeck_libvirt_rpc::{
    DomainRef,
    protocol::{error_code, guest},
    xdr::{Reader, Writer},
};

use super::fake::{Outcome, Shared, uuid_of};

/// `VIR_ERR_INVALID_ARG`: what a flag that is not allowed answers.
const INVALID_ARG: i32 = 8;

/// `VIR_ERR_OPERATION_FAILED`: what the agent's refusal ("has been disabled") comes as.
const OPERATION_FAILED: i32 = 9;

pub fn is_guest(procedure: i32) -> bool {
    guest::ROWS.iter().any(|row| row.number == procedure)
}

pub fn serve(shared: &Shared, procedure: i32, args: &mut Reader<'_>) -> Outcome {
    let domain = DomainRef::read(args).unwrap();
    // The client sends no mount points and no flags; the daemon would refuse anything else, and so
    // does this one, so a test that passes proves the client never sends them.
    let mountpoints = args.count("mountpoints", 256, 4).unwrap();
    let flags = args.u32().unwrap();
    if mountpoints != 0 {
        return Err((
            error_code::ARGUMENT_UNSUPPORTED,
            "mount points are not served".to_owned(),
        ));
    }
    if flags != 0 {
        return Err((INVALID_ARG, "flags are not served".to_owned()));
    }
    if let Some(code) = *shared.deny.lock().unwrap() {
        return Err((code, "Operation not authorized".to_owned()));
    }
    let mut world = shared.world.lock().unwrap();
    let found = world
        .domains
        .iter_mut()
        .find(|d| uuid_of(d) == domain.uuid)
        .ok_or_else(|| (error_code::NO_DOMAIN, "Domain not found".to_owned()))?;
    let freezing = procedure == guest::DOMAIN_FSFREEZE;
    if let Ok(uuid) = DomainUuid::from_bytes(domain.uuid) {
        let call = if freezing {
            Call::FreezeGuest(uuid)
        } else {
            Call::ThawGuest(uuid)
        };
        shared.calls.lock().unwrap().push(call);
    }
    // What the agent does, scripted: a code to answer with, after the call was seen.
    if let Some(code) = *shared.guest_error.lock().unwrap() {
        return Err((code, "scripted".to_owned()));
    }
    let done = if freezing {
        found.freeze()
    } else {
        found.thaw()
    };
    match done {
        Ok(count) => {
            let mut out = Writer::new();
            out.i32(i32::try_from(count).unwrap());
            Ok(out.into_bytes())
        }
        Err(HvError::Guest(GuestFault::NotRunning)) => Err((
            error_code::OPERATION_INVALID,
            "domain is not running".to_owned(),
        )),
        Err(HvError::Guest(GuestFault::AgentUnavailable)) => Err((
            error_code::AGENT_UNRESPONSIVE,
            "QEMU guest agent is not connected".to_owned(),
        )),
        Err(HvError::Failed(text)) => Err((OPERATION_FAILED, text.as_str().to_owned())),
        Err(other) => panic!("the world only fails like a guest: {other:?}"),
    }
}
