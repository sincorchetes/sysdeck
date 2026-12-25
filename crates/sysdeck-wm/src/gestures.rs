//! Swipes, pinches and holds of a touchpad, handed to what is under the pointer
//! (`pointer-gestures`), except the swipes that are the compositor's (`swipe.rs`: out of the
//! box, three fingers, which change the workspace), which no program sees.

use sysdeck_compositor::backend::input::{
    Event, GestureBeginEvent, GestureEndEvent, GesturePinchUpdateEvent, GestureSwipeUpdateEvent,
    InputBackend, InputEvent,
};
use sysdeck_compositor::input::pointer::{
    GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent,
    GesturePinchUpdateEvent as PinchUpdate, GestureSwipeBeginEvent, GestureSwipeEndEvent,
    GestureSwipeUpdateEvent as SwipeUpdate,
};
use sysdeck_compositor::utils::SERIAL_COUNTER;

use sysdeck_wm_tree::{Direction, WorkspaceNumber};

use crate::state::State;
use crate::swipe::{Step, Swipe, Trigger};

impl State {
    /// The workspace before or after the one shown on the screen with the keyboard, if there
    /// is one: the first and the last have no other side.
    pub fn step_workspace(&mut self, step: Step) {
        let now = self.desktop.current().get();
        let next = match step {
            Step::Previous => now.checked_sub(1),
            Step::Next => now.checked_add(1),
        };
        if let Some(number) = next.and_then(WorkspaceNumber::new) {
            self.desktop.show(number);
            self.arrange();
        }
    }

    /// The fingers and the trigger of a swipe that begins and is the compositor's: not while the
    /// screen is locked, and only if the table has something for that number of fingers.
    fn compositors_swipe<B: InputBackend>(
        &mut self,
        event: &InputEvent<B>,
    ) -> Option<(u32, Trigger)> {
        let InputEvent::GestureSwipeBegin { event } = event else {
            return None;
        };
        if self.lock.is_locked() {
            return None;
        }
        let fingers = event.fingers();
        let swipes = self.swipes();
        swipes.is_ours(fingers).then(|| (fingers, swipes.trigger()))
    }

    /// Does what the table says for a swipe of these fingers that went this way, if anything.
    fn do_swipe(&mut self, swipe: Option<(u32, Direction)>) {
        let action = swipe.and_then(|(fingers, way)| self.swipes().action(fingers, way));
        if let Some(action) = action {
            self.run(action);
        }
    }

    pub fn gesture<B: InputBackend>(&mut self, event: InputEvent<B>) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        let ours = self.compositors_swipe(&event);
        match event {
            // Not while the screen is locked: then every swipe goes where it always went.
            InputEvent::GestureSwipeBegin { .. } if ours.is_some() => {
                self.touchpads.swipe = ours.map(|(fingers, trigger)| Swipe::new(fingers, trigger));
                return;
            }
            InputEvent::GestureSwipeUpdate { event } if self.touchpads.swipe.is_some() => {
                let fired = self.touchpads.swipe.as_mut().and_then(|swipe| {
                    let by = event.delta();
                    swipe.add((by.x, by.y));
                    Some((swipe.fingers(), swipe.fire()?))
                });
                self.do_swipe(fired);
                return;
            }
            InputEvent::GestureSwipeEnd { event } if self.touchpads.swipe.is_some() => {
                let ended =
                    self.touchpads.swipe.take().and_then(|swipe| {
                        Some((swipe.fingers(), swipe.direction(event.cancelled())?))
                    });
                self.do_swipe(ended);
                return;
            }
            InputEvent::GestureSwipeBegin { event } => {
                let begin = GestureSwipeBeginEvent {
                    serial,
                    time: event.time(),
                    fingers: event.fingers(),
                };
                pointer.gesture_swipe_begin(self, &begin);
            }
            InputEvent::GestureSwipeUpdate { event } => {
                let update = SwipeUpdate {
                    time: event.time(),
                    delta: event.delta(),
                };
                pointer.gesture_swipe_update(self, &update);
            }
            InputEvent::GestureSwipeEnd { event } => {
                let end = GestureSwipeEndEvent {
                    serial,
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                pointer.gesture_swipe_end(self, &end);
            }
            InputEvent::GesturePinchBegin { event } => {
                let begin = GesturePinchBeginEvent {
                    serial,
                    time: event.time(),
                    fingers: event.fingers(),
                };
                pointer.gesture_pinch_begin(self, &begin);
            }
            InputEvent::GesturePinchUpdate { event } => {
                let update = PinchUpdate {
                    time: event.time(),
                    delta: event.delta(),
                    scale: event.scale(),
                    rotation: event.rotation(),
                };
                pointer.gesture_pinch_update(self, &update);
            }
            InputEvent::GesturePinchEnd { event } => {
                let end = GesturePinchEndEvent {
                    serial,
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                pointer.gesture_pinch_end(self, &end);
            }
            InputEvent::GestureHoldBegin { event } => {
                let begin = GestureHoldBeginEvent {
                    serial,
                    time: event.time(),
                    fingers: event.fingers(),
                };
                pointer.gesture_hold_begin(self, &begin);
            }
            InputEvent::GestureHoldEnd { event } => {
                let end = GestureHoldEndEvent {
                    serial,
                    time: event.time(),
                    cancelled: event.cancelled(),
                };
                pointer.gesture_hold_end(self, &end);
            }
            _ => return,
        }
        pointer.frame(self);
    }
}
