//! The typed parameters of the bulk stats, as the fake daemon writes them.

use sysdeck_libvirt::WorldDomain;
use sysdeck_libvirt_rpc::{protocol::flags, xdr::Writer};

/// One typed parameter: the name, the type of the union and the value.
#[derive(Clone)]
pub enum Typed {
    Int(i32),
    UInt(u32),
    ULLong(u64),
    Text(&'static str),
}

pub fn put(out: &mut Writer, field: &str, value: Typed) {
    out.string("field", field, 256).unwrap();
    match value {
        Typed::Int(n) => out.i32(1).i32(n),
        Typed::UInt(n) => out.i32(2).u32(n),
        Typed::ULLong(n) => out.i32(4).u64(n),
        Typed::Text(s) => out.i32(7).string("s", s, 256).unwrap(),
    };
}

/// What the groups asked for say about a domain. The disks and the cards are two each, so the
/// client has something to sum, and a parameter that is not a counter is among them.
pub fn params(domain: &WorldDomain, stats: u32, out: &mut Writer) {
    let mut list: Vec<(String, Typed)> = vec![];
    let mut add = |name: &str, value: Typed| list.push((name.to_owned(), value));
    if stats & flags::STATS_STATE != 0 {
        add("state.state", Typed::Int(domain.raw.state));
        add("state.reason", Typed::Int(0));
    }
    if stats & flags::STATS_BALLOON != 0 {
        add("balloon.maximum", Typed::ULLong(domain.raw.memory_kib));
        if let Some(current) = domain.stats.balloon_kib {
            add("balloon.current", Typed::ULLong(current));
        }
    }
    if stats & flags::STATS_VCPU != 0 {
        add("vcpu.maximum", Typed::UInt(domain.raw.vcpus));
        add("vcpu.current", Typed::UInt(domain.raw.vcpus));
    }
    if stats & flags::STATS_CPU_TOTAL != 0 {
        add("cpu.time", Typed::ULLong(domain.stats.cpu_time_ns));
    }
    let halves = |total: u64| (total / 2, total - total / 2);
    for (on, family, rx, tx) in [
        (
            flags::STATS_BLOCK,
            "block",
            ("rd", domain.stats.disk_read_bytes),
            ("wr", domain.stats.disk_write_bytes),
        ),
        (
            flags::STATS_INTERFACE,
            "net",
            ("rx", domain.stats.net_rx_bytes),
            ("tx", domain.stats.net_tx_bytes),
        ),
    ] {
        if stats & on == 0 {
            continue;
        }
        add(&format!("{family}.count"), Typed::UInt(2));
        add(&format!("{family}.0.name"), Typed::Text("first"));
        for (half, _) in [(0, ()), (1, ())] {
            for (kind, total) in [rx, tx] {
                let (low, high) = halves(total);
                add(
                    &format!("{family}.{half}.{kind}.bytes"),
                    Typed::ULLong(if half == 0 { low } else { high }),
                );
            }
        }
    }
    out.u32(list.len() as u32);
    list.into_iter()
        .for_each(|(name, value)| put(out, &name, value));
}
