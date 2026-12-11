//! Swipes, pinches and holds of a touchpad, handed to what is under the pointer
//! (`pointer-gestures`). The compositor keeps none for itself.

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

use crate::state::State;

impl State {
    pub fn gesture<B: InputBackend>(&mut self, event: InputEvent<B>) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        match event {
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
