//! The cases about the serial console. A transport that has none must say `Unsupported`, as its
//! capability says; one that has it must give the same bytes in both directions.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use super::{Harness, expect_err, uuid_of};
use crate::error::HvError;
use crate::hypervisor::Hypervisor;
use crate::world::{World, WorldDomain};
use sysdeck_machine_spec::Connection;

fn running_with(printed: &[u8]) -> World {
    let mut world = World::sample(2);
    world.domains[0].raw.state = 1;
    world.domains[0].console = printed.to_vec();
    world
}

pub fn console_is_a_capability_of_the_transport<H: Harness>() {
    let harness = H::start(Connection::Session, running_with(b"x"));
    let hv = harness.hypervisor();
    assert_eq!(hv.capabilities().console, H::CONSOLE);
    if !H::CONSOLE {
        let uuid = uuid_of(&WorldDomain::sample(0));
        assert!(matches!(
            expect_err(hv.open_console(uuid)),
            HvError::Unsupported(_)
        ));
    }
}

pub fn console_gives_what_the_guest_prints<H: Harness>() {
    if !H::CONSOLE {
        return;
    }
    let printed = b"SeaBIOS\r\n\x1b]52;c;AAAA\x07login: ";
    let world = running_with(printed);
    let harness = H::start(Connection::Session, world.clone());
    let console = harness
        .hypervisor()
        .open_console(uuid_of(&world.domains[0]))
        .unwrap();
    let mut got = Vec::new();
    let mut output = console.output;
    output.read_to_end(&mut got).unwrap();
    // The bytes are given as they are: filtering them is for whoever shows them.
    assert_eq!(got, printed);
}

pub fn console_sends_what_is_typed<H: Harness>() {
    if !H::CONSOLE {
        return;
    }
    let world = running_with(b"");
    let harness = H::start(Connection::Session, world.clone());
    let mut console = harness
        .hypervisor()
        .open_console(uuid_of(&world.domains[0]))
        .unwrap();
    console.input.write_all(b"root\n").unwrap();
    console.input.write_all(&vec![b'a'; 100_000]).unwrap();
    let wanted = [b"root\n".to_vec(), vec![b'a'; 100_000]].concat();
    let until = Instant::now() + Duration::from_secs(5);
    while harness.console_received() != wanted && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(harness.console_received(), wanted);
}

pub fn console_of_an_unknown_machine_is_not_found<H: Harness>() {
    if !H::CONSOLE {
        return;
    }
    let harness = H::start(Connection::Session, running_with(b"x"));
    let stranger = uuid_of(&WorldDomain::sample(9));
    assert_eq!(
        expect_err(harness.hypervisor().open_console(stranger)),
        HvError::NotFound
    );
}

pub fn console_of_a_machine_that_is_off_is_refused<H: Harness>() {
    if !H::CONSOLE {
        return;
    }
    let world = running_with(b"x");
    let harness = H::start(Connection::Session, world.clone());
    let off = uuid_of(&world.domains[1]);
    assert!(matches!(
        expect_err(harness.hypervisor().open_console(off)),
        HvError::Failed(_)
    ));
}
