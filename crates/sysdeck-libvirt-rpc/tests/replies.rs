//! A daemon that lies: replies that are not what the contract allows must be `Malformed` or
//! `TooMany`, never a panic and never taken for the truth.

mod support;

use std::time::Duration;

use support::{
    answer, daemon, handshake, mine,
    stats::{Typed, put},
};
use sysdeck_libvirt::{DomainUuid, HvError, Hypervisor, WorldDomain};
use sysdeck_libvirt_rpc::{
    DomainRef, Header, Kind, Packet, RpcHypervisor, Status, protocol::PROGRAM, xdr::Writer,
};
use sysdeck_machine_spec::Connection;
use sysdeck_testutil::TempDir;

const BUDGET: Duration = Duration::from_secs(5);

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&WorldDomain::sample(index).raw.uuid).unwrap()
}

fn client(path: &std::path::Path, owner: u32) -> RpcHypervisor {
    RpcHypervisor::at(path, owner, Connection::System, BUDGET)
}

fn reference(index: usize) -> DomainRef {
    DomainRef {
        name: format!("vm{index}"),
        uuid: uuid(index).to_bytes(),
        id: -1,
    }
}

/// A reply to the bulk stats with one record of `params`.
fn stats_record(who: &DomainRef, params: &[(&str, Typed)]) -> Vec<u8> {
    let mut out = Writer::new();
    out.u32(1);
    who.write(&mut out).unwrap();
    out.u32(params.len() as u32);
    for (name, value) in params {
        put(&mut out, name, value.clone());
    }
    out.into_bytes()
}

/// Runs `script` as the daemon after the handshake and returns what the client made of the
/// first list it asked for.
fn list_against(
    script: impl FnOnce(&mut std::os::unix::net::UnixStream, Packet) + Send + 'static,
) -> HvError {
    let dir = TempDir::new("rpc-hostile");
    let (path, daemon) = daemon(&dir, move |mut stream| {
        handshake(&mut stream);
        let call = Packet::read(&mut stream).unwrap();
        script(&mut stream, call);
    });
    let error = client(&path, mine(&dir)).list_domains().unwrap_err();
    daemon.join().unwrap();
    error
}

#[test]
fn a_reply_with_more_than_the_bound_of_parameters_is_refused() {
    let error = list_against(|stream, call| {
        let mut out = Writer::new();
        out.u32(1);
        reference(0).write(&mut out).unwrap();
        out.u32(4097);
        answer(stream, &call, &out.into_bytes());
    });
    assert_eq!(
        error,
        HvError::TooMany {
            what: "parameters",
            limit: 4096
        }
    );
}

#[test]
fn a_parameter_of_an_unknown_type_or_of_the_wrong_one_is_malformed() {
    let error = list_against(|stream, call| {
        let mut out = Writer::new();
        out.u32(1);
        reference(0).write(&mut out).unwrap();
        out.u32(1)
            .string("f", "state.state", 64)
            .unwrap()
            .i32(9)
            .u32(0);
        answer(stream, &call, &out.into_bytes());
    });
    assert!(matches!(error, HvError::Malformed(_)));
    let error = list_against(|stream, call| {
        let params = [
            ("state.state", Typed::UInt(1)),
            ("vcpu.maximum", Typed::UInt(1)),
            ("balloon.maximum", Typed::ULLong(1)),
        ];
        answer(stream, &call, &stats_record(&reference(0), &params));
        // The two lists of the flags come before the domains are put together.
        for _ in 0..2 {
            let list = Packet::read(stream).unwrap();
            answer(stream, &list, &[0; 8]);
        }
    });
    assert!(
        matches!(error, HvError::Malformed(_)),
        "a state of the wrong type"
    );
}

#[test]
fn a_reply_with_something_left_over_is_malformed() {
    let error = list_against(|stream, call| {
        let mut bytes = stats_record(&reference(0), &[]);
        bytes.extend_from_slice(&[0; 4]);
        answer(stream, &call, &bytes);
    });
    assert!(matches!(error, HvError::Malformed(_)));
}

#[test]
fn an_event_in_place_of_the_reply_is_malformed_and_ends_the_connection() {
    let error = list_against(|stream, call| {
        let header = Header {
            program: PROGRAM,
            version: 1,
            procedure: call.header.procedure,
            kind: Kind::Event,
            serial: call.header.serial,
            status: Status::Ok,
        };
        Packet::new(header, vec![]).write(stream).unwrap();
    });
    assert!(matches!(error, HvError::Malformed(_)));
}

#[test]
fn the_stats_of_another_domain_are_not_taken_for_the_one_asked() {
    let dir = TempDir::new("rpc-other");
    let (path, daemon) = daemon(&dir, |mut stream| {
        handshake(&mut stream);
        let lookup = Packet::read(&mut stream).unwrap();
        let mut out = Writer::new();
        reference(0).write(&mut out).unwrap();
        answer(&mut stream, &lookup, &out.into_bytes());
        let stats = Packet::read(&mut stream).unwrap();
        let params = [
            ("state.state", Typed::Int(1)),
            ("vcpu.maximum", Typed::UInt(1)),
            ("balloon.maximum", Typed::ULLong(1)),
        ];
        answer(&mut stream, &stats, &stats_record(&reference(1), &params));
    });
    let result = client(&path, mine(&dir)).domain(uuid(0));
    assert!(matches!(result, Err(HvError::Malformed(_))));
    daemon.join().unwrap();
}
