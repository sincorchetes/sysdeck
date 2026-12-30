//! `sysdeck-kiosk --serve -- PROGRAM`: the login screen. The seat gives the card and the keys, the server
//! answers the one client (the greeter), and what the client draws goes to the scanout.
//!
//! One thread, one loop, one `poll` on four descriptors (the seat, the keys, the server, and a tick to look
//! at the client). It is joined here and decided elsewhere: `keys::act` says what a key is for, `screen::Shared`
//! what is shown while there is no card, `child` how the client is started, `fds` what it may cost.
//!
//! It needs a seat and a card, so the tests of this crate cannot run it: it is tried in a virtual machine and
//! on a real machine, as `--through-seat` and `--keys` are.

mod open;
mod screens;

use std::cell::RefCell;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sysdeck_kiosk_wayland::{Kiosk, Mode, keymap};

use crate::bench::Screen;
use crate::card::Card;
use crate::child::Client;
use crate::cli::Bench;
use crate::comeback::Comeback;
use crate::fds;
use crate::hotplug::Hotplug;
use crate::keys::{self, Action, Chords};
use crate::libinput::Input;
use crate::output;
use crate::plug::Plug;
use crate::screen::{Lost, Shared, Slot};
use crate::session::{Change, Session};
use crate::wall::Wall;
use open::{
    Scanout, Seat, add_input, borrowed, build_wall, list_input, open_card, open_input,
    start_client, step,
};
use screens::keys_of;

/// How long the seat has to give the console before the run is given up.
const SEAT_WAIT: Duration = Duration::from_secs(3);

/// How long the card is waited for when the console returns and it is not back (a resume that is slow):
/// past it the kiosk ends, and is started again.
const CARD_WAIT: Duration = Duration::from_secs(10);

/// How long the loop waits for something to happen before it looks at the client again.
const TICK: Duration = Duration::from_secs(1);

pub fn run(request: &Bench) -> Result<(), String> {
    Machine::start(request)?.serve()
}

/// Everything the loop holds. The order is the order in which it is let go: the client and the server first,
/// then the keys and the card, the seat last.
struct Machine {
    client: Option<Client>,
    kiosk: Kiosk,
    input: Input,
    /// What `/dev/input` had, to take a keyboard that is plugged in later.
    hotplug: Hotplug,
    screen: Slot<Wall<Scanout>>,
    /// Set by the presenter when a picture could not be shown.
    lost: Lost,
    chords: Chords,
    /// Which outputs are shown, to know when they are not.
    plug: Plug,
    /// How long the card is waited for when the console returns and it is not back.
    comeback: Comeback,
    /// The card, while the kiosk has the console: it is kept open while the wall is made again.
    device: Option<Card>,
    path: PathBuf,
    /// Whether the kiosk has the console: the seat says it does not while another one is shown.
    enabled: bool,
    seat: Seat,
}

impl Machine {
    fn start(request: &Bench) -> Result<Self, String> {
        let seat = Rc::new(RefCell::new(step("open the seat", Session::open())?));
        step(
            "wait for the console",
            borrowed(&seat)?.wait_enabled(SEAT_WAIT),
        )?;
        let card = open_card(&seat, &request.card)?;
        let outputs = step("find the outputs", output::find_all(&card, true))?;
        let plug = Plug::new(keys_of(&outputs));
        let wall = build_wall(&card, outputs)?
            .ok_or_else(|| format!("{}: no screen is connected", request.card.display()))?;
        let size = wall.size();
        let mode = Mode {
            width: size.0,
            height: size.1,
            refresh: wall.refresh_hz().saturating_mul(1000),
        };
        let screen = Slot::default();
        *screen
            .try_borrow_mut()
            .map_err(|_| "the screen is in use".to_owned())? = Some(wall);
        let text = keymap::machine().map_err(|e| e.to_string())?;
        let lost = Lost::default();
        let shared = Shared {
            slot: Rc::clone(&screen),
            lost: Rc::clone(&lost),
        };
        let mut kiosk = Kiosk::new(mode, &text, Box::new(shared)).map_err(|e| e.to_string())?;
        let (input, hotplug) = open_input(&seat)?;
        let (client, stream) = start_client(&request.client)?;
        step("give the client its socket", kiosk.connect(stream))?;
        Ok(Self {
            client: Some(client),
            kiosk,
            input,
            hotplug,
            screen,
            lost,
            chords: Chords::default(),
            plug,
            comeback: Comeback::new(CARD_WAIT),
            device: Some(card),
            path: request.card.clone(),
            enabled: true,
            seat,
        })
    }

    /// Turns until the kiosk is to end, and then ends the client also when a turn failed: what ended
    /// the run is said first.
    fn serve(&mut self) -> Result<(), String> {
        let ran = loop {
            match self.turn() {
                Ok(true) => {}
                Ok(false) => break Ok(()),
                Err(error) => break Err(error),
            }
        };
        let finished = self.finish();
        ran.and(finished)
    }

    /// One turn of the loop: wait, and take what the seat, the keys and the client said. `false` when the
    /// kiosk is to end.
    fn turn(&mut self) -> Result<bool, String> {
        self.wait()?;
        // What the seat said first, so that a console that went again is not tried for a card it has not.
        // A card that was not back at the console's return is tried again at each tick.
        let tried = self.take_seat()?;
        if !tried && self.waiting_for_the_card() {
            self.resume()?;
        }
        self.take_keys()?;
        self.take_new_keyboards();
        let running = self.take_client()?;
        if !running || self.client_gone()? {
            return Ok(false);
        }
        self.replug()?;
        Ok(true)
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

    /// What the seat said, in order. Whether the card was tried for.
    fn take_seat(&mut self) -> Result<bool, String> {
        let changes = step("read the seat", borrowed(&self.seat)?.dispatch())?;
        let mut tried = false;
        for change in changes {
            match change {
                Change::Disabled => self.suspend(),
                Change::Enabled => {
                    tried = true;
                    self.resume()?;
                }
            }
        }
        Ok(tried)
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

    /// Gives libinput the devices of input that appeared since the last look, at most once a tick and only
    /// while the kiosk has the console (the seat opens nothing otherwise). A folder that cannot be listed
    /// is said, and the keys that there are still work.
    fn take_new_keyboards(&mut self) {
        let now = Instant::now();
        if !self.enabled || !self.hotplug.due(now) {
            return;
        }
        match list_input() {
            Ok(listed) => {
                let fresh = self.hotplug.fresh(listed, now);
                add_input(&mut self.input, &fresh);
            }
            Err(error) => eprintln!("sysdeck-kiosk: list the devices of input: {error}"),
        }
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
    /// What the server found wrong is read first: a client that cannot be ended does not hide it.
    fn finish(&mut self) -> Result<(), String> {
        let failure = self.kiosk.failure().map(str::to_owned);
        let status = match self.client.take().map(Client::stop) {
            Some(Ok(status)) => Some(status),
            Some(Err(error)) => {
                eprintln!("sysdeck-kiosk: the client could not be ended: {error}");
                None
            }
            None => None,
        };
        if let Some(reason) = failure {
            return Err(reason);
        }
        match status {
            Some(status) if !status.success() => Err(format!("the client ended: {status}")),
            _ => Ok(()),
        }
    }
}
