//! What `serve` opens before it loops: the wall of screens, the keys, and the client.

use std::cell::{RefCell, RefMut};
use std::ffi::OsString;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::rc::Rc;

use crate::bench::Screen;
use crate::card::Card;
use crate::child::{self, Client};
use crate::keys;
use crate::libinput::Input;
use crate::output::Output;
use crate::scanout::DumbScanout;
use crate::session::Session;
use crate::step::during;
use crate::wall::Wall;

/// Where the devices of input are.
const INPUT: &str = "/dev/input";

pub type Scanout = DumbScanout<Card>;
pub type Seat = Rc<RefCell<Session>>;

/// Makes the error of a step into the text that ends the run.
pub fn step<T>(name: &'static str, result: io::Result<T>) -> Result<T, String> {
    result.map_err(during(name)).map_err(|e| e.to_string())
}

pub fn borrowed(seat: &Seat) -> Result<RefMut<'_, Session>, String> {
    seat.try_borrow_mut()
        .map_err(|_| "the seat is in use".to_owned())
}

/// The card, through the seat. It stays open while the wall is made again as screens come and go: the seat
/// does not give a device that it still has.
pub fn open_card(seat: &Seat, path: &Path) -> Result<Card, String> {
    step(
        "open the card through the seat",
        borrowed(seat)?.open_device(path),
    )
    .map(Card::Seat)
    .map_err(|e| format!("{}: {e}", path.display()))
}

/// A scanout for each of `outputs`, in a wall; `None` if there are none. The first must work; one of the
/// others that does not is said and left out, so that a screen that cannot be used does not take the
/// login away from the ones that can.
pub fn build_wall(card: &Card, outputs: Vec<Output>) -> Result<Option<Wall<Scanout>>, String> {
    let mut screens = Vec::new();
    for (index, output) in outputs.into_iter().enumerate() {
        let name = output.name.clone();
        let (width, height) = output.mode.size();
        // A mode with no pixels would be the smallest, and so the size of the picture, which cannot be.
        if width == 0 || height == 0 {
            eprintln!("sysdeck-kiosk: output {name} left out: its mode has no size");
            continue;
        }
        let made = card
            .duplicate()
            .and_then(|own| DumbScanout::new(own, output, false));
        match (made, index) {
            (Ok(scanout), _) => {
                eprintln!("sysdeck-kiosk info: output {name} {width}x{height}");
                screens.push(scanout);
            }
            (Err(error), 0) => return Err(format!("make the scanout of {name}: {error}")),
            (Err(error), _) => eprintln!("sysdeck-kiosk: output {name} left out: {error}"),
        }
    }
    let wall = Wall::new(screens);
    if let Some(wall) = &wall {
        eprintln!(
            "sysdeck-kiosk info: {} screen(s) show the greeter, the picture is {}x{}",
            wall.len(),
            wall.size().0,
            wall.size().1
        );
    }
    Ok(wall)
}

/// The keyboards, taken through the seat. A machine with none is not an error: the screen is still shown.
pub fn open_input(seat: &Seat) -> Result<Input, String> {
    let mut input = Input::new(Rc::clone(seat));
    let nodes = step(
        "list the devices of input",
        keys::event_nodes(Path::new(INPUT)),
    )?;
    let mut taken: usize = 0;
    for node in &nodes {
        match input.add(node) {
            Ok(()) => taken = taken.saturating_add(1),
            // Most of what is in `/dev/input` is no keyboard (the power button, the speaker, the mouse): libinput
            // says no to those, and it is not a warning.
            Err(error) => eprintln!("sysdeck-kiosk info: skipped {}: {error}", node.display()),
        }
    }
    if taken == 0 {
        eprintln!("sysdeck-kiosk: no device of input was taken: the screen has no keys");
    }
    Ok(input)
}

/// Starts the program, with the socket and with nothing else of the kiosk's.
pub fn start_client(client: &[OsString]) -> Result<(Client, UnixStream), String> {
    let leaks = step("look at the descriptors", child::leaks())?;
    if !leaks.is_empty() {
        return Err(format!("descriptors would reach the client: {leaks:?}"));
    }
    let (program, arguments) = client
        .split_first()
        .ok_or_else(|| "there is no program to run".to_owned())?;
    step("start the client", child::spawn(program, arguments))
}
