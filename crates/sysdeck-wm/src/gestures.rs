//! Swipes, pinches and holds of a touchpad, handed to what is under the pointer
//! (`pointer-gestures`), except the swipes that are the compositor's (`swipe.rs`: out of the
//! box, three fingers, which change the workspace), which no program sees.

use smithay::backend::input::{
    Event, GestureBeginEvent, GestureEndEvent, GesturePinchUpdateEvent, GestureSwipeUpdateEvent,
    InputBackend, InputEvent,
};
use smithay::input::pointer::{
    GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent,
    GesturePinchUpdateEvent as PinchUpdate, GestureSwipeBeginEvent, GestureSwipeEndEvent,
    GestureSwipeUpdateEvent as SwipeUpdate,
};
use smithay::utils::SERIAL_COUNTER;

use sysdeck_wm_tree::WorkspaceNumber;

use crate::state::State;
use crate::swipe::{Step, Swipe};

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

    pub fn gesture<B: InputBackend>(&mut self, event: InputEvent<B>) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        match event {
            // Not while the screen is locked: then every swipe goes where it always went.
            InputEvent::GestureSwipeBegin { event }
                if self.swipes.is_ours(event.fingers()) && !self.lock.is_locked() =>
            {
                self.touchpads.swipe = Some(Swipe::new(event.fingers()));
                return;
            }
            InputEvent::GestureSwipeUpdate { event } if self.touchpads.swipe.is_some() => {
                if let Some(swipe) = &mut self.touchpads.swipe {
                    let by = event.delta();
                    swipe.add((by.x, by.y));
                }
                return;
            }
            InputEvent::GestureSwipeEnd { event } if self.touchpads.swipe.is_some() => {
                let action = self.touchpads.swipe.take().and_then(|swipe| {
                    let way = swipe.direction(event.cancelled())?;
                    self.swipes.action(swipe.fingers(), way)
                });
                if let Some(action) = action {
                    self.run(action);
                }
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
