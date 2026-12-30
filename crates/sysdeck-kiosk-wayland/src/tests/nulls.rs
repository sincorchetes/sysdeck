//! A string of length 0 is a null string on the wire, and wayland-backend 0.3.17 panicked on one
//! where the protocol does not allow it: in `wl_registry.bind`, and in every generated parser
//! (docs/design/kiosk-audit.md, F1). With the patch of vendor/wayland-backend the client is
//! disconnected with an error and the server goes on. These tests fail if the patch is dropped
//! while upstream still has the panic.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use super::harness::serve;

const DISPLAY: u32 = 1;
const REGISTRY: u32 = 2;
/// The code of `wl_display.error` for a request that is not right.
const INVALID_METHOD: u32 = 1;

/// One request: the object, the opcode and the words of its arguments.
fn request(object: u32, opcode: u16, words: &[u32]) -> Vec<u8> {
    let size = u32::try_from(8 + 4 * words.len()).unwrap();
    let mut bytes = Vec::new();
    for word in [object, size << 16 | u32::from(opcode)].iter().chain(words) {
        bytes.extend_from_slice(&word.to_ne_bytes());
    }
    bytes
}

/// A string as its words: the length with the NUL, then the bytes, padded to four.
fn string(text: &str) -> Vec<u32> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
    let mut words = vec![u32::try_from(text.len() + 1).unwrap()];
    words.extend(
        bytes
            .chunks(4)
            .map(|four| u32::from_ne_bytes(four.try_into().unwrap())),
    );
    words
}

/// The events that arrive until the server closes the socket or stops talking: (object, opcode,
/// the words of the arguments).
fn events(socket: &mut UnixStream) -> Vec<(u32, u16, Vec<u32>)> {
    socket
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 4096];
    while let Ok(read) = socket.read(&mut chunk) {
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    let words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|four| u32::from_ne_bytes(*four))
        .collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at + 2 <= words.len() {
        let size = usize::try_from(words[at + 1] >> 16).unwrap() / 4;
        let opcode = u16::try_from(words[at + 1] & 0xffff).unwrap();
        found.push((words[at], opcode, words[at + 2..at + size].to_vec()));
        at += size;
    }
    found
}

/// The names of the globals, from the `wl_registry.global` events.
fn global(events: &[(u32, u16, Vec<u32>)], interface: &str) -> (u32, u32) {
    let wanted = string(interface);
    events
        .iter()
        .find(|(object, opcode, words)| {
            *object == REGISTRY && *opcode == 0 && words[1..].starts_with(&wanted)
        })
        .map(|(_, _, words)| (words[0], words[words.len() - 1]))
        .unwrap_or_else(|| panic!("no {interface} in {events:?}"))
}

fn refused_with_invalid_method(events: &[(u32, u16, Vec<u32>)]) -> bool {
    events.iter().any(|(object, opcode, words)| {
        *object == DISPLAY && *opcode == 0 && words[1] == INVALID_METHOD
    })
}

#[test]
fn a_null_interface_in_a_bind_disconnects_the_client_and_the_server_lives() {
    let (mut socket, mut served) = serve();
    let mut sent = request(DISPLAY, 1, &[REGISTRY]);
    // wl_registry.bind(1, null, 1, 3): the length of the string is 0.
    sent.extend(request(REGISTRY, 0, &[1, 0, 1, 3]));
    socket.write_all(&sent).unwrap();
    let heard = events(&mut socket);
    assert!(refused_with_invalid_method(&heard), "{heard:?}");
    // The thread of the server ended without a panic (`ended` would panic on one).
    let _said = served.ended();
}

#[test]
fn a_null_title_disconnects_the_client_and_the_server_lives() {
    let (mut socket, mut served) = serve();
    socket.write_all(&request(DISPLAY, 1, &[REGISTRY])).unwrap();
    let globals = events(&mut socket);
    let (compositor, _) = global(&globals, "wl_compositor");
    let (shell, version) = global(&globals, "xdg_wm_base");
    let bind = |name: u32, interface: &str, version: u32, id: u32| {
        let mut words = vec![name];
        words.extend(string(interface));
        words.extend([version, id]);
        request(REGISTRY, 0, &words)
    };
    let mut sent = bind(compositor, "wl_compositor", 1, 3);
    sent.extend(request(3, 0, &[4])); // wl_compositor.create_surface(4)
    sent.extend(bind(shell, "xdg_wm_base", version, 5));
    sent.extend(request(5, 2, &[6, 4])); // xdg_wm_base.get_xdg_surface(6, 4)
    sent.extend(request(6, 1, &[7])); // xdg_surface.get_toplevel(7)
    sent.extend(request(7, 2, &[0])); // xdg_toplevel.set_title(null)
    socket.write_all(&sent).unwrap();
    let heard = events(&mut socket);
    assert!(refused_with_invalid_method(&heard), "{heard:?}");
    let _said = served.ended();
}
