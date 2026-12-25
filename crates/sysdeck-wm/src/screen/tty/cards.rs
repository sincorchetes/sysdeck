//! The graphics cards that drive monitors: usually one. With `SYSDECK_WM_CARDS=all` every card
//! there is, each drawing for its own monitors with its own renderer. The first does the rest
//! of the work too (the buffers that programs hand over, the pictures of the screen), so a
//! program that draws on it and shows on another card goes through `shm`, or through a buffer
//! the other card can take.

use std::iter;

use sysdeck_compositor::backend::session::Session;
use sysdeck_compositor::backend::session::libseat::LibSeatSession;
use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::reexports::input::Libinput;
use sysdeck_monitors::Entry;

use super::connectors::Anchor;
use super::hdr::report::{monitors_of, tell};
use super::{Tty, card, color, events};
use crate::app::App;
use crate::screen::Timings;
use crate::state::State;

pub struct Cards {
    session: LibSeatSession,
    libinput: Libinput,
    /// The one the work is done on.
    first: Tty,
    /// The others, in the order they were opened.
    others: Vec<Tty>,
    /// False while another console is on the screen.
    active: bool,
    /// What the first monitor of the first card gives the mirrors, which may be on any card.
    anchor: Option<Anchor>,
}

impl Cards {
    pub fn open(
        events: &LoopHandle<'static, App>,
        state: &mut State,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let (mut session, seat_events) = LibSeatSession::new()?;
        let paths = card::chosen(&session.seat())?;
        let libinput = events::listen_session(events, &session, seat_events)?;
        let mut rest = paths.iter();
        let first_path = rest.next().ok_or("there is no graphics card")?;
        let first = Tty::open(events, state, &mut session, 0, first_path, None)?;
        let primary = first.as_primary();
        let mut others = Vec::new();
        for (index, path) in (1..).zip(rest) {
            let card = Tty::open(events, state, &mut session, index, path, Some(&primary));
            match card {
                Ok(card) => others.push(card),
                // A card that does not open is left out, as long as the first one does.
                Err(error) => eprintln!("sysdeck-wm: {} is left out: {error}", path.display()),
            }
        }
        state.follow_wishes(events);
        color::follow_the_clock(events);
        let mut cards = Self {
            session,
            libinput,
            first,
            others,
            active: true,
            anchor: None,
        };
        cards.set_up_again(state);
        if cards.each().all(|card| card.monitors.is_empty()) {
            return Err("no monitor is connected".into());
        }
        state.on_bare_screen();
        state.offer_presentation();
        // Programs name a shape only if we can draw it.
        if cards.first.cursor.has_theme() {
            state.offer_cursor_shapes();
        }
        // The pointer starts where it is seen.
        state.point_at_the_middle();
        Ok(cards)
    }

    fn each(&self) -> impl Iterator<Item = &Tty> {
        iter::once(&self.first).chain(self.others.iter())
    }

    fn each_mut(&mut self) -> impl Iterator<Item = &mut Tty> {
        iter::once(&mut self.first).chain(self.others.iter_mut())
    }

    /// The card that was opened in this place, if it did open.
    pub fn card_mut(&mut self, index: usize) -> Option<&mut Tty> {
        self.each_mut().find(|card| card.index == index)
    }

    pub fn timings(&self) -> &Timings {
        &self.first.painter.timings
    }

    /// Applies what is wanted of the monitors of every card.
    pub fn set_up_again(&mut self, state: &mut State) {
        if !self.active {
            return;
        }
        let indexes: Vec<usize> = self.each().map(|card| card.index).collect();
        for index in indexes {
            self.scan(index, state);
        }
        self.publish(state);
    }

    /// The same for one card, whose monitors came or went.
    pub fn set_up_card_again(&mut self, index: usize, state: &mut State) {
        if !self.active {
            return;
        }
        self.scan(index, state);
        self.publish(state);
    }

    /// Looks at the monitors of a card. Whether another card has one that is driven decides
    /// whether this one is made to drive one that was not wanted, to have something to show.
    fn scan(&mut self, index: usize, state: &mut State) {
        let elsewhere = self
            .each()
            .any(|card| card.index != index && !card.monitors.is_empty());
        let anchor = self.anchor;
        let found = self
            .card_mut(index)
            .and_then(|card| card.scan(state, elsewhere, anchor));
        // The first card is scanned first, so the others find what the mirrors take from it.
        if index == 0 {
            self.anchor = found;
        }
    }

    /// Tells the screens where they are and sysdeck which monitors there are, those of all the
    /// cards together.
    fn publish(&self, state: &mut State) {
        let seen: Vec<Entry> = self
            .each()
            .flat_map(|card| card.seen.iter().cloned())
            .collect();
        state.screens_changed();
        state.tell_monitors(&seen);
        self.tell_hdr(state);
        state.needs_redraw = true;
    }

    /// Tells how each monitor of every card is with regard to HDR, if it was asked for.
    fn tell_hdr(&self, state: &State) {
        let Some(folders) = state.wishes.folders() else {
            return;
        };
        let monitors = monitors_of(self.each().flat_map(|card| {
            card.monitors
                .iter()
                .map(|monitor| (monitor.output.name(), monitor.hdr))
        }));
        if let Err(error) = tell(folders, state.compat.color.mode, &monitors) {
            eprintln!("sysdeck-wm: could not tell the HDR of the monitors: {error}");
        }
    }

    /// Answers the programs that handed over a buffer of a card: the first.
    pub fn take_buffers(&mut self, state: &mut State) {
        self.first.take_buffers(state);
    }

    pub fn tint(&mut self, state: &State) {
        self.each_mut().for_each(|card| card.tint(state));
    }

    pub fn redraw_if_needed(&mut self, state: &mut State) {
        if let Some(console) = state.switch_to.take()
            && let Err(error) = self.session.change_vt(console)
        {
            eprintln!("sysdeck-wm: could not change console: {error}");
        }
        if !self.active {
            return;
        }
        let all = std::mem::take(&mut state.needs_redraw);
        for card in self.each_mut() {
            card.redraw_if_needed(all, state);
        }
        if std::mem::take(&mut state.hdr_changed) {
            self.tell_hdr(state);
        }
    }

    /// Another console takes the screen and the input.
    pub fn pause(&mut self) {
        self.active = false;
        self.libinput.suspend();
        self.each_mut().for_each(Tty::pause);
    }

    pub fn resume(&mut self, state: &mut State) {
        if self.libinput.resume().is_err() {
            eprintln!("sysdeck-wm: the keyboard and the pointer did not come back");
        }
        self.each_mut().for_each(Tty::resume);
        self.active = true;
        // Monitors may have come or gone while we were away.
        self.set_up_again(state);
    }
}
