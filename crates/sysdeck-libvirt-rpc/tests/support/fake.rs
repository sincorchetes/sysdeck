//! A fake libvirtd that serves a `World` over a private socket and records what it was asked in
//! the terms of the contract (`Call`). It was written from `remote_protocol.x`, as the client
//! was, so the two agree by construction; a real daemon is what step 10 asks.

use std::{
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

use super::{act, console, guest, stats::params};
use sysdeck_libvirt::{Call, DomainUuid, World, WorldDomain, XmlKind};
use sysdeck_libvirt_rpc::{
    DomainRef, Header, Kind, Packet, Status,
    protocol::{error_code, flags, read, write},
    xdr::{Reader, Writer},
};
use sysdeck_testutil::TempDir;

#[derive(Default)]
pub struct Shared {
    pub world: Mutex<World>,
    pub calls: Mutex<Vec<Call>>,
    /// Hang up on the next call, without answering.
    pub hang_up: AtomicBool,
    /// Refuse every change with this code, as polkit does when it says no.
    pub deny: Mutex<Option<i32>>,
    pub connections: Mutex<usize>,
    /// Answer the freeze and the thaw with this code, as an agent that fails does.
    pub guest_error: Mutex<Option<i32>>,
    /// What the client typed on the console of a machine.
    pub console_in: Mutex<Vec<u8>>,
}

pub struct Fake {
    _dir: TempDir,
    pub path: PathBuf,
    pub shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Fake {
    pub fn start(world: World) -> Self {
        let dir = TempDir::new("rpc-fake");
        let path = dir.path().join("libvirt-sock");
        let listener = UnixListener::bind(&path).unwrap();
        let shared = Arc::new(Shared::default());
        *shared.world.lock().unwrap() = world;
        let stop = Arc::new(AtomicBool::new(false));
        let (state, halt) = (shared.clone(), stop.clone());
        let thread = thread::spawn(move || {
            for stream in listener.incoming() {
                if halt.load(Ordering::SeqCst) {
                    return;
                }
                if let Ok(stream) = stream {
                    *state.connections.lock().unwrap() += 1;
                    serve(stream, &state);
                }
            }
        });
        Self {
            _dir: dir,
            path,
            shared,
            stop,
            thread: Some(thread),
        }
    }

    pub fn owner(&self) -> u32 {
        super::mine(&self._dir)
    }

    pub fn calls(&self) -> Vec<Call> {
        self.shared.calls.lock().unwrap().clone()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.path);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(mut stream: UnixStream, shared: &Shared) {
    while let Ok(call) = Packet::read(&mut stream) {
        if shared.hang_up.swap(false, Ordering::SeqCst) {
            return;
        }
        let (status, payload) = match handle(shared, &call) {
            Ok(payload) => (Status::Ok, payload),
            Err((code, text)) => (Status::Error, failure(code, &text)),
        };
        let header = Header {
            kind: Kind::Reply,
            status,
            ..call.header
        };
        let sent = Packet::new(header, payload).write(&mut stream);
        if sent.is_err() || call.header.procedure == 2 {
            return;
        }
        let opened = status == Status::Ok && call.header.procedure == write::DOMAIN_OPEN_CONSOLE;
        if opened {
            // The rest of this connection is the stream of the console.
            console::stream(&mut stream, shared, &call);
            return;
        }
    }
}

fn failure(code: i32, text: &str) -> Vec<u8> {
    let mut out = Writer::new();
    out.i32(code)
        .i32(0)
        .u32(1)
        .string("text", text, 4096)
        .unwrap()
        .i32(2);
    out.u32(0).u32(0).u32(0).u32(0).i32(0).i32(0).u32(0);
    out.into_bytes()
}

pub type Outcome = Result<Vec<u8>, (i32, String)>;

fn handle(shared: &Shared, call: &Packet) -> Outcome {
    let mut args = Reader::new(&call.payload);
    let world = shared.world.lock().unwrap().clone();
    let record = |call: Call| shared.calls.lock().unwrap().push(call);
    let mut out = Writer::new();
    match call.header.procedure {
        66 => {
            out.u32(1).u32(0);
        }
        1 | 2 => {}
        read::CONNECT_LIST_ALL_DOMAINS => {
            args.i32().unwrap();
            let wanted = args.u32().unwrap();
            let chosen: Vec<&WorldDomain> = world
                .domains
                .iter()
                .filter(|d| selected(d, wanted))
                .collect();
            out.u32(chosen.len() as u32);
            chosen
                .iter()
                .for_each(|d| reference(d).write(&mut out).unwrap());
            out.u32(chosen.len() as u32);
        }
        read::DOMAIN_LOOKUP_BY_UUID => {
            let uuid = args.fixed::<16>().unwrap();
            find(&world, uuid)?;
            reference(find(&world, uuid)?).write(&mut out).unwrap();
        }
        read::CONNECT_GET_ALL_DOMAIN_STATS => {
            let count = args.count("doms", 4096, 24).unwrap();
            let named: Vec<[u8; 16]> = (0..count)
                .map(|_| DomainRef::read(&mut args).unwrap().uuid)
                .collect();
            let (stats, wanted) = (args.u32().unwrap(), args.u32().unwrap());
            record(if stats & flags::STATS_STATE != 0 {
                Call::ListDomains
            } else {
                Call::DomainStats
            });
            let chosen: Vec<&WorldDomain> = world
                .domains
                .iter()
                .filter(|d| {
                    if named.is_empty() {
                        selected(d, wanted)
                    } else {
                        named.contains(&uuid_of(d))
                    }
                })
                .collect();
            out.u32(chosen.len() as u32);
            for domain in chosen {
                reference(domain).write(&mut out).unwrap();
                params(domain, stats, &mut out);
            }
        }
        read::DOMAIN_GET_XML_DESC => {
            let domain = find(&world, DomainRef::read(&mut args).unwrap().uuid)?;
            let (kind, text) = if args.u32().unwrap() & flags::XML_INACTIVE != 0 {
                (XmlKind::Inactive, &domain.xml_inactive)
            } else {
                (XmlKind::Live, &domain.xml_live)
            };
            record(Call::DomainXml(
                DomainUuid::from_bytes(uuid_of(domain)).unwrap(),
                kind,
            ));
            out.opaque("xml", text, usize::MAX).unwrap();
        }
        read::DOMAIN_GET_AUTOSTART => {
            let domain = find(&world, DomainRef::read(&mut args).unwrap().uuid)?;
            out.bool(domain.raw.autostart);
        }
        read::DOMAIN_IS_PERSISTENT => {
            let domain = find(&world, DomainRef::read(&mut args).unwrap().uuid)?;
            out.bool(domain.raw.persistent);
        }
        write::DOMAIN_OPEN_CONSOLE => return console::check(shared, &mut args),
        asked if guest::is_guest(asked) => return guest::serve(shared, asked, &mut args),
        change if act::is_change(change) => return act::change(shared, change, &mut args),
        other => {
            return Err((
                error_code::NO_SUPPORT,
                format!("procedure {other} is not served"),
            ));
        }
    }
    Ok(out.into_bytes())
}

/// `VIR_CONNECT_LIST_DOMAINS_INACTIVE`: only the fake needs it, the client asks for no filter.
const INACTIVE: u32 = 1 << 1;

/// A uuid that is not one is sent as the nil uuid, which the client must refuse.
pub fn uuid_of(domain: &WorldDomain) -> [u8; 16] {
    DomainUuid::parse(&domain.raw.uuid).map_or([0; 16], DomainUuid::to_bytes)
}

pub fn find(world: &World, uuid: [u8; 16]) -> Result<&WorldDomain, (i32, String)> {
    world
        .domains
        .iter()
        .find(|d| uuid_of(d) == uuid)
        .ok_or_else(|| {
            (
                error_code::NO_DOMAIN,
                "Domain not found: no domain with matching uuid".to_owned(),
            )
        })
}

pub fn reference(domain: &WorldDomain) -> DomainRef {
    let id = if domain.raw.is_active() { 7 } else { -1 };
    DomainRef {
        name: domain.raw.name.clone(),
        uuid: uuid_of(domain),
        id,
    }
}

/// The filters of a list or of the bulk stats.
fn selected(domain: &WorldDomain, wanted: u32) -> bool {
    let state_ok = match (wanted & flags::LIST_ACTIVE != 0, wanted & INACTIVE != 0) {
        (false, false) => true,
        (active, inactive) => {
            (active && domain.raw.is_active()) || (inactive && !domain.raw.is_active())
        }
    };
    state_ok
        && (wanted & flags::LIST_AUTOSTART == 0 || domain.raw.autostart)
        && (wanted & flags::LIST_PERSISTENT == 0 || domain.raw.persistent)
}
