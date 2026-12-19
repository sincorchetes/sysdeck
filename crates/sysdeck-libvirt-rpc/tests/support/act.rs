//! The procedures that change a machine, in the fake daemon: each is recorded as the `Call::Act`
//! of the contract, and applied to the world the way libvirt would.

use sysdeck_libvirt::{Action, Call, DomainUuid};
use sysdeck_libvirt_rpc::{
    DomainRef,
    protocol::{error_code, write},
    xdr::{Reader, Writer},
};

use super::fake::{Outcome, Shared, reference, uuid_of};

/// What libvirt says for an operation that is not valid in the state of the domain.
const OPERATION_INVALID: i32 = 55;

pub fn is_change(procedure: i32) -> bool {
    write::ROWS
        .iter()
        .any(|row| row.number == procedure && procedure != write::DOMAIN_OPEN_CONSOLE)
}

pub fn change(shared: &Shared, procedure: i32, args: &mut Reader<'_>) -> Outcome {
    let domain = DomainRef::read(args).unwrap();
    let (action, has_flags) = match procedure {
        write::DOMAIN_CREATE_WITH_FLAGS => (Action::Start, true),
        write::DOMAIN_SHUTDOWN_FLAGS => (Action::Shutdown, true),
        write::DOMAIN_DESTROY_FLAGS => (Action::ForceOff, true),
        write::DOMAIN_REBOOT => (Action::Reboot, true),
        write::DOMAIN_SUSPEND => (Action::Suspend, false),
        write::DOMAIN_RESUME => (Action::Resume, false),
        write::DOMAIN_SET_AUTOSTART => (Action::Autostart(args.bool().unwrap()), false),
        other => return Err((error_code::NO_SUPPORT, format!("{other} is not a change"))),
    };
    // The client never sends flags: the ones for the guest agent would ask polkit for more.
    if has_flags && args.u32().unwrap() != 0 {
        return Err((error_code::NO_SUPPORT, "flags are not served".to_owned()));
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
    if let Ok(uuid) = DomainUuid::from_bytes(domain.uuid) {
        shared.calls.lock().unwrap().push(Call::Act(uuid, action));
    }
    if !found.perform(action) {
        return Err((
            OPERATION_INVALID,
            "Requested operation is not valid".to_owned(),
        ));
    }
    let mut out = Writer::new();
    if procedure == write::DOMAIN_CREATE_WITH_FLAGS {
        reference(found).write(&mut out).unwrap();
    }
    Ok(out.into_bytes())
}
