//! `sysdeck-kiosk --serve -- PROGRAM`: the login screen. The seat gives the card and the keys, the server
//! answers the one client (the greeter), and what the client draws goes to the scanout.
//!
//! One thread, one loop, one `poll` on four descriptors (the seat, the keys, the server, and a tick to look
//! at the client). It is joined here and decided elsewhere: `keys::act` says what a key is for, `screen::Shared`
//! what is shown while there is no card, `child` how the client is started, `fds` what it may cost.
//!
//! It needs a seat and a card, so the tests of this crate cannot run it: it is tried in a virtual machine and
//! on a real machine, as `--through-seat` and `--keys` are.

use std::cell::{RefCell, RefMut};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sysdeck_kiosk_wayland::{Kiosk, Mode, keymap};

use crate::bench::Screen;
use crate::card::Card;
use crate::child::{self, Client};
use crate::cli::Bench;
use crate::fds;
use crate::keys::{self, Action, Chords};
use crate::libinput::Input;
use crate::output;
use crate::scanout::DumbScanout;
use crate::screen::{Shared, Slot};
use crate::session::{Change, Session};
use crate::step::during;

/// How long the seat has to give the console before the run is given up.
const SEAT_WAIT: Duration = Duration::from_secs(3);

/// Where the devices of input are.
const INPUT: &str = "/dev/input";

/// How long the loop waits for something to happen before it looks at the client again.
const TICK: Duration = Duration::from_secs(1);

type Scanout = DumbScanout<Card>;
type Seat = Rc<RefCell<Session>>;

pub fn run(request: &Bench) -> Result<(), String> {
    Machine::start(request)?.serve()
}

/// Makes the error of a step into the text that ends the run.
fn step<T>(name: &'static str, result: io::Result<T>) -> Result<T, String> {
    result.map_err(during(name)).map_err(|e| e.to_string())
}

fn borrowed(seat: &Seat) -> Result<RefMut<'_, Session>, String> {
    seat.try_borrow_mut()
        .map_err(|_| "the seat is in use".to_owned())
}

/// Everything the loop holds. The order is the order in which it is let go: the client and the server first,
/// then the keys and the card, the seat last.
struct Machine {
    client: Option<Client>,
    kiosk: Kiosk,
    input: Input,
    screen: Slot<Scanout>,
    chords: Chords,
    card: PathBuf,
    size: (u32, u32),
    /// Whether the kiosk has the console: the seat says it does not while another one is shown.
    enabled: bool,
    seat: Seat,
}

/// The card, through the seat, as a scanout of its first connected output.
fn open_scanout(seat: &Seat, path: &Path) -> Result<Scanout, String> {
    let device = step(
        "open the card through the seat",
        borrowed(seat)?.open_device(path),
    )
    .map_err(|e| format!("{}: {e}", path.display()))?;
    let card = Card::Seat(device);
    let output = step("find an output", output::find(&card))?;
    step("make the scanout", DumbScanout::new(card, output, false))
}

/// The keyboards, taken through the seat. A machine with none is not an error: the screen is still shown.
fn open_input(seat: &Seat) -> Result<Input, String> {
    let mut input = Input::new(Rc::clone(seat));
    let nodes = step(
        "list the devices of input",
        keys::event_nodes(Path::new(INPUT)),
    )?;
    let mut taken: usize = 0;
    for node in &nodes {
        match input.add(node) {
            Ok(()) => taken = taken.saturating_add(1),
            Err(error) => eprintln!("sysdeck-kiosk: skipped {}: {error}", node.display()),
        }
    }
    if taken == 0 {
        eprintln!("sysdeck-kiosk: no device of input was taken: the screen has no keys");
    }
    Ok(input)
}

/// Starts the program, with the socket and with nothing else of the kiosk's.
fn start_client(
    client: &[std::ffi::OsString],
) -> Result<(Client, std::os::unix::net::UnixStream), String> {
    let leaks = step("look at the descriptors", child::leaks())?;
    if !leaks.is_empty() {
        return Err(format!("descriptors would reach the client: {leaks:?}"));
    }
    let (program, arguments) = client
        .split_first()
        .ok_or_else(|| "there is no program to run".to_owned())?;
    step("start the client", child::spawn(program, arguments))
}

impl Machine {
    fn start(request: &Bench) -> Result<Self, String> {
        let seat = Rc::new(RefCell::new(step("open the seat", Session::open())?));
        step(
            "wait for the console",
            borrowed(&seat)?.wait_enabled(SEAT_WAIT),
        )?;
        let scanout = open_scanout(&seat, &request.card)?;
        let size = scanout.size();
        let mode = Mode {
            width: size.0,
            height: size.1,
            refresh: scanout.refresh_hz().saturating_mul(1000),
        };
        let screen = Slot::default();
        *screen
            .try_borrow_mut()
            .map_err(|_| "the screen is in use".to_owned())? = Some(scanout);
        let text = keymap::machine().map_err(|e| e.to_string())?;
        let mut kiosk = Kiosk::new(mode, &text, Box::new(Shared(Rc::clone(&screen))))
            .map_err(|e| e.to_string())?;
        let input = open_input(&seat)?;
        let (client, stream) = start_client(&request.client)?;
        step("give the client its socket", kiosk.connect(stream))?;
        Ok(Self {
            client: Some(client),
            kiosk,
            input,
            screen,
            chords: Chords::default(),
            card: request.card.clone(),
            size,
            enabled: true,
            seat,
        })
    }

    fn serve(&mut self) -> Result<(), String> {
        loop {
            self.wait()?;
            self.take_seat()?;
            self.take_keys()?;
            let running = self.take_client()?;
            if !running || self.client_gone()? {
                return self.finish();
            }
        }
    }

    /// Waits for up to a tick for the seat, the keys or the client to have something to say.
    fn wait(&self) -> Result<(), String> {
        let timeout = Timespec {
            tv_sec: i64::try_from(TICK.as_secs()).unwrap_or(1),
            tv_nsec: 0,
        };
        let mut seat = borrowed(&self.seat)?;
        let seat_fd = step("watch the seat", seat.fd())?;
        let input_fd = self.input.fd();
        let kiosk_fd = self.kiosk.fd();
        let mut fds = [
            PollFd::new(&seat_fd, PollFlags::IN),
            PollFd::new(&input_fd, PollFlags::IN),
            PollFd::new(&kiosk_fd, PollFlags::IN),
        ];
        step(
            "wait",
            poll(&mut fds, Some(&timeout))
                .map(drop)
                .map_err(io::Error::from),
        )
    }

    fn take_seat(&mut self) -> Result<(), String> {
        let changes = step("read the seat", borrowed(&self.seat)?.dispatch())?;
        for change in changes {
            match change {
                Change::Disabled => self.suspend(),
                Change::Enabled => self.resume()?,
            }
        }
        Ok(())
    }

    /// The console was taken: the card and the keys are let go, in this order, and the seat is told.
    fn suspend(&mut self) {
        self.enabled = false;
        if let Ok(mut slot) = self.screen.try_borrow_mut() {
            *slot = None;
        }
        self.input.suspend();
        let released = borrowed(&self.seat)
            .and_then(|mut seat| seat.release_devices().map_err(|error| error.to_string()));
        if let Err(error) = released {
            eprintln!("sysdeck-kiosk: handing the devices back: {error}");
        }
    }

    /// The console is back: the card and the keys are opened again, and the whole picture is shown.
    fn resume(&mut self) -> Result<(), String> {
        let scanout = open_scanout(&self.seat, &self.card)?;
        if scanout.size() != self.size {
            return Err("the screen came back with another size".to_owned());
        }
        *self
            .screen
            .try_borrow_mut()
            .map_err(|_| "the screen is in use".to_owned())? = Some(scanout);
        if let Err(error) = self.input.resume() {
            eprintln!("sysdeck-kiosk: the keys: {error}");
        }
        self.enabled = true;
        self.kiosk.repaint();
        Ok(())
    }

    fn take_keys(&mut self) -> Result<(), String> {
        for key in step("read the keys", self.input.dispatch())? {
            match keys::act(self.chords.feed(key), self.enabled) {
                Action::Send(key) => self.kiosk.key(key.time, key.code, key.pressed),
                Action::Console(console) => self.switch(console),
                Action::Nothing => {}
            }
        }
        Ok(())
    }

    /// Asks for a console. The seat may not do it, and that is not the end of the login screen.
    fn switch(&mut self, console: u32) {
        let asked = borrowed(&self.seat)
            .and_then(|mut seat| seat.switch_to(console).map_err(|error| error.to_string()));
        if let Err(error) = asked {
            eprintln!("sysdeck-kiosk: console F{console}: {error}");
        }
    }

    /// Takes what the client sent. `false` when the server is to end: the client left, or it failed.
    fn take_client(&mut self) -> Result<bool, String> {
        let running = step("take what the client sent", self.kiosk.dispatch())?;
        let held = step("count the descriptors", fds::open())?;
        if fds::too_many(held) {
            return Err(format!("the client made the kiosk hold {held} descriptors"));
        }
        Ok(running)
    }

    fn client_gone(&mut self) -> Result<bool, String> {
        match self.client.as_mut() {
            Some(client) => Ok(step("look at the client", client.exited())?.is_some()),
            None => Ok(true),
        }
    }

    /// Ends the client if it is still there, and says why the run ended: well if the client left well.
    fn finish(&mut self) -> Result<(), String> {
        let status = match self.client.take() {
            Some(client) => Some(step("end the client", client.stop())?),
            None => None,
        };
        if let Some(reason) = self.kiosk.failure() {
            return Err(reason.to_owned());
        }
        match status {
            Some(status) if !status.success() => Err(format!("the client ended: {status}")),
            _ => Ok(()),
        }
    }
}
