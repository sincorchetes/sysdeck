//! The console goes to another and comes back: what the window is told of the keyboard.

use super::client::connected;
use super::raw::Keyboard;

const A: u32 = 30;
const CONTROL: u32 = 29;

/// Roundtrips until the client has heard `count` events of the keyboard.
fn until(client: &mut super::client::Client, count: usize) {
    for _ in 0..200 {
        if client.raw.keyboard.len() >= count {
            return;
        }
        client.roundtrip().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("{:?}", client.raw.keyboard);
}

#[test]
fn a_keyboard_that_leaves_is_told_so_and_hears_no_key_until_it_enters_again() {
    let mut client = connected();
    let _window = client.window();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    let before = client.raw.keyboard.len();
    client.served.blur();
    until(&mut client, before + 1);
    assert!(
        matches!(client.raw.keyboard[before], Keyboard::Leave(_)),
        "{:?}",
        client.raw.keyboard
    );
    // The keys of the machine while the console is another's are not for the window.
    client.served.key(A, true);
    client.served.key(A, false);
    client.roundtrip().unwrap();
    client.roundtrip().unwrap();
    assert_eq!(
        client.raw.keyboard.len(),
        before + 1,
        "{:?}",
        client.raw.keyboard
    );
    // It enters again, told of the modifiers right after, and the keys are heard.
    client.served.focus();
    until(&mut client, before + 3);
    assert!(matches!(
        client.raw.keyboard[before + 1],
        Keyboard::Enter(_)
    ));
    assert!(matches!(
        client.raw.keyboard[before + 2],
        Keyboard::Modifiers { depressed: 0, .. }
    ));
    client.served.key(A, true);
    until(&mut client, before + 4);
    assert!(matches!(
        client.raw.keyboard[before + 3],
        Keyboard::Key {
            key: A,
            pressed: true,
            ..
        }
    ));
}

#[test]
fn a_modifier_that_was_down_when_the_console_went_is_not_down_when_it_comes_back() {
    let mut client = connected();
    let _window = client.window();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    client.served.key(CONTROL, true);
    until(&mut client, 6);
    // The release of the key goes to the console that has the keyboard now, and the kiosk never sees it.
    client.served.blur();
    client.served.focus();
    let before = client.raw.keyboard.len();
    // The window is told at once that nothing is held: it does not wait for the next modifier
    // (audit of 2026-12-30, S-01).
    until(&mut client, before + 3);
    assert!(
        matches!(
            client.raw.keyboard[before..before + 3],
            [
                Keyboard::Leave(_),
                Keyboard::Enter(_),
                Keyboard::Modifiers { depressed: 0, .. }
            ]
        ),
        "{:?}",
        &client.raw.keyboard[before..]
    );
    // Control goes down again: for a state that had forgotten it was down, that is a change of modifiers,
    // which is told; for one that had not, Control would be down twice and nothing would change.
    client.served.key(CONTROL, true);
    until(&mut client, before + 5);
    let events = &client.raw.keyboard[before + 3..];
    let told = events
        .iter()
        .any(|event| matches!(event, Keyboard::Modifiers { depressed: 4, .. }));
    assert!(told, "{events:?}");
}

#[test]
fn leaving_twice_or_entering_without_having_left_says_nothing_more() {
    let mut client = connected();
    let _window = client.window();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    let before = client.raw.keyboard.len();
    client.served.focus();
    client.served.blur();
    client.served.blur();
    client.served.focus();
    client.served.focus();
    // One leave and one enter with its modifiers, in this order.
    until(&mut client, before + 3);
    client.roundtrip().unwrap();
    client.roundtrip().unwrap();
    let events = &client.raw.keyboard[before..];
    assert!(
        matches!(
            events,
            [
                Keyboard::Leave(_),
                Keyboard::Enter(_),
                Keyboard::Modifiers { .. }
            ]
        ),
        "{events:?}"
    );
}
