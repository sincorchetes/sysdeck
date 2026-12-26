//! The keys the bar takes: only while the menu of an app of the tray is open, which asks the
//! compositor for the keyboard.

use std::time::Duration;

use sysdeck_wayland::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_wayland::reexports::calloop::{LoopHandle, RegistrationToken};
use sysdeck_wayland::seat::Seat;
use sysdeck_wayland::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keyboards, Keysym, Modifiers, RepeatInfo,
};

use super::Bar;
use crate::menu::Key;

/// What a key means for the menu, if anything.
fn key_of(keysym: Keysym) -> Option<Key> {
    match keysym {
        Keysym::Up | Keysym::KP_Up => Some(Key::Up),
        Keysym::Down | Keysym::KP_Down => Some(Key::Down),
        Keysym::Left | Keysym::KP_Left => Some(Key::Left),
        Keysym::Right | Keysym::KP_Right => Some(Key::Right),
        Keysym::Return | Keysym::KP_Enter | Keysym::space => Some(Key::Enter),
        Keysym::Escape => Some(Key::Escape),
        _ => None,
    }
}

/// The keys that go on when held down: those that move over the entries. Choosing or closing
/// is done once.
pub fn repeating(keysym: Keysym) -> Option<Key> {
    key_of(keysym).filter(|k| matches!(k, Key::Up | Key::Down | Key::Left | Key::Right))
}

/// The time between two repetitions, or `None` where the compositor says there is none (a rate
/// of zero).
fn interval(info: RepeatInfo) -> Option<Duration> {
    (info.rate > 0).then(|| Duration::from_millis(u64::from(1000 / info.rate).max(1)))
}

/// The key that is held down, and how the compositor says it goes on. The program makes the
/// repetition, with a timer of the loop.
#[derive(Default)]
pub struct Repeat {
    info: Option<RepeatInfo>,
    held: Option<(Keysym, RegistrationToken)>,
}

impl Repeat {
    /// How the compositor says a key is repeated.
    pub fn told(&mut self, info: RepeatInfo) {
        self.info = Some(info);
    }

    /// `keysym` went down: after the delay, and then at the rate, `key` is pressed again until
    /// `stop`. Where the compositor said nothing (or no repetition), it is not repeated.
    pub fn start(&mut self, events: &LoopHandle<'static, Bar>, keysym: Keysym, key: Key) {
        self.stop(events);
        let Some(info) = self.info else {
            return;
        };
        let Some(every) = interval(info) else {
            return;
        };
        let delay = Duration::from_millis(u64::from(info.delay));
        let timer = Timer::from_duration(delay);
        let token = events.insert_source(timer, move |_, (), bar| {
            bar.menu_key(key);
            TimeoutAction::ToDuration(every)
        });
        self.held = token.ok().map(|token| (keysym, token));
    }

    /// The key that is held (`keysym`) was released: it is not repeated any more.
    pub fn released(&mut self, events: &LoopHandle<'static, Bar>, keysym: Keysym) {
        if self.held.as_ref().is_some_and(|(held, _)| *held == keysym) {
            self.stop(events);
        }
    }

    pub fn stop(&mut self, events: &LoopHandle<'static, Bar>) {
        if let Some((_, token)) = self.held.take() {
            events.remove(token);
        }
    }
}

impl KeyboardHandler for Bar {
    fn keyboards(&mut self) -> &mut Keyboards {
        &mut self.keyboards
    }

    fn press_key(&mut self, _: &Seat, event: KeyEvent) {
        let Some(key) = key_of(event.keysym) else {
            return;
        };
        self.menu_key(key);
        if let Some(key) = repeating(event.keysym) {
            self.repeat.start(&self.events, event.keysym, key);
        }
    }

    fn release_key(&mut self, _: &Seat, event: KeyEvent) {
        self.repeat.released(&self.events, event.keysym);
    }

    // The keyboard went to another surface: a key that was held is not ours any more.
    fn leave(
        &mut self,
        _: &Seat,
        _: &sysdeck_wayland::reexports::wayland_client::protocol::wl_surface::WlSurface,
    ) {
        self.repeat.stop(&self.events);
    }

    fn update_modifiers(&mut self, _: &Seat, _: Modifiers) {}

    fn repeat_info(&mut self, _: &Seat, info: RepeatInfo) {
        self.repeat.told(info);
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_wayland::reexports::calloop::EventLoop;

    use super::*;

    #[test]
    fn the_keys_of_a_menu_are_the_arrows_enter_space_and_escape() {
        assert_eq!(key_of(Keysym::Down), Some(Key::Down));
        assert_eq!(key_of(Keysym::KP_Up), Some(Key::Up));
        assert_eq!(key_of(Keysym::Return), Some(Key::Enter));
        assert_eq!(key_of(Keysym::space), Some(Key::Enter));
        assert_eq!(key_of(Keysym::Escape), Some(Key::Escape));
        assert_eq!(key_of(Keysym::a), None);
    }

    #[test]
    fn only_the_arrows_go_on_when_held() {
        assert_eq!(repeating(Keysym::Down), Some(Key::Down));
        assert_eq!(repeating(Keysym::Return), None);
        assert_eq!(repeating(Keysym::Escape), None);
    }

    #[test]
    fn the_time_between_repetitions_comes_from_the_rate() {
        let at = |rate| interval(RepeatInfo { rate, delay: 600 });
        assert_eq!(at(25), Some(Duration::from_millis(40)));
        assert_eq!(at(1000), Some(Duration::from_millis(1)));
        assert_eq!(at(0), None);
    }

    #[test]
    fn the_four_arrows_are_keys_of_a_menu() {
        assert_eq!(key_of(Keysym::Left), Some(Key::Left));
        assert_eq!(key_of(Keysym::KP_Left), Some(Key::Left));
        assert_eq!(key_of(Keysym::Right), Some(Key::Right));
        assert_eq!(key_of(Keysym::KP_Right), Some(Key::Right));
        assert_eq!(repeating(Keysym::Left), Some(Key::Left));
        assert_eq!(repeating(Keysym::Right), Some(Key::Right));
    }

    fn the_loop() -> EventLoop<'static, Bar> {
        EventLoop::try_new().expect("a loop")
    }

    fn held(repeat: &Repeat) -> Option<Keysym> {
        repeat.held.as_ref().map(|(keysym, _)| *keysym)
    }

    #[test]
    fn a_key_is_not_repeated_until_the_compositor_says_how() {
        let looping = the_loop();
        let mut repeat = Repeat::default();
        repeat.start(&looping.handle(), Keysym::Down, Key::Down);
        assert_eq!(held(&repeat), None);
        repeat.told(RepeatInfo {
            rate: 0,
            delay: 600,
        });
        repeat.start(&looping.handle(), Keysym::Down, Key::Down);
        assert_eq!(held(&repeat), None);
    }

    #[test]
    fn a_key_that_is_held_is_repeated_until_it_is_released() {
        let looping = the_loop();
        let mut repeat = Repeat::default();
        repeat.told(RepeatInfo {
            rate: 25,
            delay: 600,
        });
        repeat.start(&looping.handle(), Keysym::Down, Key::Down);
        assert_eq!(held(&repeat), Some(Keysym::Down));
        // Another key being released does not stop it.
        repeat.released(&looping.handle(), Keysym::Up);
        assert_eq!(held(&repeat), Some(Keysym::Down));
        repeat.released(&looping.handle(), Keysym::Down);
        assert_eq!(held(&repeat), None);
    }

    #[test]
    fn a_second_key_takes_the_place_of_the_first_and_stop_lets_go() {
        let looping = the_loop();
        let mut repeat = Repeat::default();
        repeat.told(RepeatInfo {
            rate: 25,
            delay: 600,
        });
        repeat.start(&looping.handle(), Keysym::Down, Key::Down);
        repeat.start(&looping.handle(), Keysym::Up, Key::Up);
        assert_eq!(held(&repeat), Some(Keysym::Up));
        repeat.stop(&looping.handle());
        assert_eq!(held(&repeat), None);
    }
}
