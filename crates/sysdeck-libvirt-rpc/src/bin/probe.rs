//! The VM tests of step 10 run this client against a real libvirtd (`nix/tests/libvirt-rpc.nix`):
//! each mode says `PASS name` or `FAIL name: why`, and the exit code is not zero if any failed.
//! It is a test tool and is not installed by the module of NixOS.
//!
//! `actions`                 the polkit action of every procedure of the table
//! `connect ok|denied`       a connection, and whether libvirt lets this user in
//! `read UUID`               the reads, on the machine the test defined
//! `act UUID ACTION ok|denied`  one change (`start` or `forceoff`) and what polkit said
//! `lifecycle UUID`          the seven actions of a machine, one after another
//! `freeze UUID` / `thaw UUID`  the freeze or the thaw of the file systems of a guest, by its agent:
//!                           prints `FREEZE`/`THAW`, the uuid and `ok <n>` or `error <what>`, and
//!                           never fails by itself: what was answered is for the test to judge
//! `console UUID ok|denied`  the serial console of a machine that runs: prints READY, then waits
//!                           for the guest to print the banner of its BIOS

use std::{
    io::{Read, Write},
    process::ExitCode,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use sysdeck_libvirt::{Action, DomainState, DomainUuid, HvError, Hypervisor, Pin, XmlKind, act};
use sysdeck_libvirt_rpc::{RpcHypervisor, protocol::table};

#[derive(Default)]
struct Report {
    failed: bool,
    /// When the last check ended, so each line says how long its step took.
    last: Option<Instant>,
}

impl Report {
    fn check(&mut self, name: &str, result: Result<(), String>) {
        let now = Instant::now();
        let took = now.duration_since(self.last.unwrap_or(now)).as_millis();
        self.last = Some(now);
        match result {
            Ok(()) => println!("PASS {name} ({took} ms)"),
            Err(why) => {
                println!("FAIL {name}: {why} ({took} ms)");
                self.failed = true;
            }
        }
    }
}

fn expect<T: PartialEq + std::fmt::Debug>(found: T, wanted: T, what: &str) -> Result<(), String> {
    if found == wanted {
        Ok(())
    } else {
        Err(format!("{what}: {found:?}, not {wanted:?}"))
    }
}

fn uuid_of(text: &str) -> DomainUuid {
    DomainUuid::parse(text).expect("the uuid of the test is valid")
}

fn wait_for(hv: &RpcHypervisor, uuid: DomainUuid, wanted: DomainState) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let state = hv.domain(uuid).map_err(|e| format!("{e:?}"))?.state();
        if state == wanted {
            return Ok(());
        }
        if Instant::now() > until {
            return Err(format!("the machine is {state:?}, not {wanted:?}"));
        }
        thread::sleep(Duration::from_millis(250));
    }
}

fn act_on(hv: &RpcHypervisor, uuid: DomainUuid, action: Action) -> Result<(), HvError> {
    let live = hv.domain(uuid)?;
    act(hv, &Pin::new(uuid, live.state(), None), action)
}

fn read(report: &mut Report, hv: &RpcHypervisor, uuid: DomainUuid) {
    let found = hv
        .list_domains()
        .map_err(|e| format!("{e:?}"))
        .and_then(|list| {
            let me = list
                .into_iter()
                .find(|d| d.uuid() == uuid)
                .ok_or("the machine is not listed")?;
            expect(me.name().as_str(), "probe", "the name")?;
            expect(me.vcpus(), 1, "the virtual CPUs")?;
            expect(me.memory_kib(), 65536, "the memory in KiB")?;
            expect(me.persistent(), true, "persistent")?;
            expect(me.autostart(), false, "autostart")
        });
    report.check("list: the machine as it was defined", found);
    let state = hv
        .domain(uuid)
        .map(|d| d.state())
        .map_err(|e| format!("{e:?}"));
    report.check(
        "domain: shut off",
        state.and_then(|s| expect(s, DomainState::ShutOff, "state")),
    );
    for (kind, name) in [(XmlKind::Inactive, "inactive"), (XmlKind::Live, "live")] {
        let xml = hv
            .domain_xml(uuid, kind)
            .map_err(|e| format!("{e:?}"))
            .and_then(|xml| {
                if xml.as_str().contains("<name>probe</name>")
                    && xml.as_str().contains(&uuid.to_string())
                {
                    Ok(())
                } else {
                    Err("the XML is not the one of the machine".to_owned())
                }
            });
        report.check(&format!("xml {name}"), xml);
    }
    let stats = hv
        .domain_stats()
        .map(|s| s.iter().all(|s| s.uuid != uuid))
        .map_err(|e| format!("{e:?}"));
    report.check(
        "stats: a machine that is off has none",
        stats.and_then(|ok| expect(ok, true, "absent")),
    );
    let stranger = uuid_of("99999999-9999-9999-9999-999999999999");
    report.check(
        "domain: a stranger is not found",
        expect(hv.domain(stranger), Err(HvError::NotFound), "answer"),
    );
    report.check(
        "xml: a stranger is not found",
        expect(
            hv.domain_xml(stranger, XmlKind::Live).map(|_| ()),
            Err(HvError::NotFound),
            "answer",
        ),
    );
}

fn lifecycle(report: &mut Report, hv: &RpcHypervisor, uuid: DomainUuid) {
    let steps = [
        (Action::Start, DomainState::Running),
        (Action::Suspend, DomainState::Paused),
        (Action::Resume, DomainState::Running),
        (Action::Reboot, DomainState::Running),
        (Action::Shutdown, DomainState::Running),
        (Action::ForceOff, DomainState::ShutOff),
    ];
    for (action, then) in steps {
        let done = act_on(hv, uuid, action)
            .map_err(|e| format!("{e:?}"))
            .and_then(|()| wait_for(hv, uuid, then));
        report.check(&format!("lifecycle {action:?} then {then:?}"), done);
        if matches!(action, Action::Start) {
            // The first `cpu-total` of a machine that has just started took 20 s in the VM of the
            // test (libvirt itself, `virsh domstats --cpu-total`, as slow), so a call that is
            // given up at 10 s is tried again: the daemon is busy with the first one.
            let stats = (0..4).find_map(|_| match hv.domain_stats() {
                Err(HvError::Unavailable(_) | HvError::TimedOut) => None,
                other => Some(other),
            });
            let stats = match stats {
                Some(Ok(s)) => s
                    .iter()
                    .find(|s| s.uuid == uuid)
                    .map(|_| ())
                    .ok_or("a running machine has stats".to_owned()),
                Some(Err(e)) => Err(format!("{e:?}")),
                None => Err("no answer in four tries".to_owned()),
            };
            report.check("stats: a running machine has some", stats);
        }
    }
    for on in [true, false] {
        let done = act_on(hv, uuid, Action::Autostart(on))
            .map_err(|e| format!("{e:?}"))
            .and_then(|()| {
                hv.domain(uuid)
                    .map_err(|e| format!("{e:?}"))
                    .and_then(|d| expect(d.autostart(), on, "autostart"))
            });
        report.check(&format!("lifecycle autostart {on}"), done);
    }
}

/// The console of a machine that runs. The test makes the guest print (it resets the machine once
/// `READY` is said), and the banner of its BIOS, which `<bios useserial='yes'/>` sends to the
/// serial port, is what is waited for.
fn console(report: &mut Report, hv: &RpcHypervisor, uuid: DomainUuid, wanted: &str) {
    let opened = hv.open_console(uuid);
    if wanted == "denied" {
        let answer = opened.map(|_| ());
        report.check(
            "console: refused by polkit",
            expect(answer, Err(HvError::Denied), "answer"),
        );
        return;
    }
    let mut console = match opened {
        Ok(console) => console,
        Err(error) => return report.check("console: opens", Err(format!("{error:?}"))),
    };
    println!("READY");
    let (printed, receive) = mpsc::channel();
    let mut output = console.output;
    thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(count) = output.read(&mut buf) {
            if count == 0 || printed.send(buf[..count].to_vec()).is_err() {
                break;
            }
        }
    });
    let (mut seen, until) = (Vec::new(), Instant::now() + Duration::from_secs(60));
    while !String::from_utf8_lossy(&seen).contains("SeaBIOS") && Instant::now() < until {
        if let Ok(bytes) = receive.recv_timeout(Duration::from_millis(500)) {
            seen.extend_from_slice(&bytes);
        }
    }
    let said = String::from_utf8_lossy(&seen).contains("SeaBIOS");
    report.check(
        "console: the guest prints on it",
        if said {
            Ok(())
        } else {
            Err(format!("{} bytes, no banner", seen.len()))
        },
    );
    let typed = console.input.write_all(b"\r").map_err(|e| e.to_string());
    report.check("console: typing is accepted", typed);
}

fn main() -> ExitCode {
    let args = match sysdeck_cli::minimal(
        "sysdeck-libvirt-rpc-probe",
        "The client of the VM tests of the libvirt RPC: each mode says PASS or FAIL. It is a test tool.",
        "actions | connect ok|denied | read UUID | act UUID ACTION ok|denied | lifecycle UUID | freeze UUID | thaw UUID | console UUID ok|denied",
    ) {
        Ok(args) => args,
        Err(code) => return ExitCode::from(code),
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (hv, mut report) = (
        RpcHypervisor::system(),
        Report {
            last: Some(Instant::now()),
            ..Report::default()
        },
    );
    match args.as_slice() {
        ["actions"] => {
            for row in table().filter(|row| !row.acl.is_empty()) {
                for action in row.polkit_actions() {
                    println!("{} {action}", row.group);
                }
            }
        }
        ["connect", wanted] => {
            let answer = hv.list_domains().map(|_| ());
            let result = match *wanted {
                "ok" => answer.map_err(|e| format!("{e:?}")),
                _ => expect(answer, Err(HvError::Denied), "answer"),
            };
            report.check(&format!("connect {wanted}"), result);
        }
        ["read", uuid] => read(&mut report, &hv, uuid_of(uuid)),
        ["lifecycle", uuid] => lifecycle(&mut report, &hv, uuid_of(uuid)),
        ["freeze", uuid] => println!("FREEZE {uuid} {}", describe(hv.freeze_guest(uuid_of(uuid)))),
        ["thaw", uuid] => println!("THAW {uuid} {}", describe(hv.thaw_guest(uuid_of(uuid)))),
        ["console", uuid, wanted] => console(&mut report, &hv, uuid_of(uuid), wanted),
        ["act", uuid, action, wanted] => {
            let action = if *action == "start" {
                Action::Start
            } else {
                Action::ForceOff
            };
            let answer = act_on(&hv, uuid_of(uuid), action);
            let result = match *wanted {
                "ok" => answer.map_err(|e| format!("{e:?}")),
                _ => expect(answer, Err(HvError::Denied), "answer"),
            };
            report.check(&format!("act {action:?} {wanted}"), result);
        }
        _ => {
            eprintln!("usage: see the top of probe.rs");
            return ExitCode::from(2);
        }
    }
    if report.failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// What a freeze or a thaw answered, in one word and what follows: `ok <number of file systems>` or
/// `error <the error>`. The test that runs the probe reads it, so it is kept exact.
fn describe(answer: Result<u32, HvError>) -> String {
    match answer {
        Ok(count) => format!("ok {count}"),
        Err(error) => format!("error {error:?}"),
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_libvirt::GuestFault;

    use super::*;

    #[test]
    fn what_a_freeze_answered_is_one_exact_line() {
        assert_eq!(describe(Ok(2)), "ok 2");
        assert_eq!(describe(Ok(0)), "ok 0");
        assert_eq!(describe(Err(HvError::Denied)), "error Denied");
        assert_eq!(
            describe(Err(HvError::Guest(GuestFault::AgentUnavailable))),
            "error Guest(AgentUnavailable)"
        );
        assert_eq!(describe(Err(HvError::NotFound)), "error NotFound");
    }
}
