//! The surface the pointer is over, and by how much what it draws is shown larger or smaller.
//!
//! A fullscreen window that is not the size of its screen is drawn scaled (`fitting.rs`), so the
//! places of the pointer are told to the program divided by that scale: what it is shown under
//! the pointer is what it is told is under it. With a scale of 1 it is the surface alone.

use std::borrow::Cow;
use std::sync::Arc;

use sysdeck_compositor::backend::input::InputTime;
use sysdeck_compositor::input::Seat;
use sysdeck_compositor::input::dnd::{DndFocus, Source};
use sysdeck_compositor::input::pointer::{
    AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
    GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
    GestureSwipeUpdateEvent, MotionEvent, PointerTarget, RelativeMotionEvent,
};
use sysdeck_compositor::reexports::wayland_server::DisplayHandle;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::utils::{IsAlive, Logical, Point, Serial};
use sysdeck_compositor::wayland::seat::WaylandFocus;

use crate::state::State;

#[derive(Debug, Clone, PartialEq)]
pub struct Scaled {
    pub surface: WlSurface,
    scale: f64,
}

impl Scaled {
    /// A scale that is not a positive number leaves the surface as it is.
    pub fn new(surface: WlSurface, scale: f64) -> Self {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        Self { surface, scale }
    }

    fn told(&self, event: &MotionEvent) -> MotionEvent {
        MotionEvent {
            location: unscaled(event.location, self.scale),
            ..event.clone()
        }
    }
}

/// A place from the corner of what is shown, as the program that draws it counts it.
#[allow(clippy::arithmetic_side_effects)]
fn unscaled(at: Point<f64, Logical>, scale: f64) -> Point<f64, Logical> {
    Point::from((at.x / scale, at.y / scale))
}

impl From<WlSurface> for Scaled {
    fn from(surface: WlSurface) -> Self {
        Self::new(surface, 1.0)
    }
}

impl IsAlive for Scaled {
    fn alive(&self) -> bool {
        self.surface.alive()
    }
}

impl WaylandFocus for Scaled {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        Some(Cow::Borrowed(&self.surface))
    }
}

impl PointerTarget<State> for Scaled {
    fn enter(&self, seat: &Seat<State>, data: &mut State, event: &MotionEvent) {
        PointerTarget::enter(&self.surface, seat, data, &self.told(event));
    }

    fn motion(&self, seat: &Seat<State>, data: &mut State, event: &MotionEvent) {
        PointerTarget::motion(&self.surface, seat, data, &self.told(event));
    }

    // What the mouse moved by is not a place: the program gets it as the device gave it.
    fn relative_motion(&self, seat: &Seat<State>, data: &mut State, event: &RelativeMotionEvent) {
        PointerTarget::relative_motion(&self.surface, seat, data, event);
    }

    fn button(&self, seat: &Seat<State>, data: &mut State, event: &ButtonEvent) {
        PointerTarget::button(&self.surface, seat, data, event);
    }

    fn axis(&self, seat: &Seat<State>, data: &mut State, frame: AxisFrame) {
        PointerTarget::axis(&self.surface, seat, data, frame);
    }

    fn frame(&self, seat: &Seat<State>, data: &mut State) {
        PointerTarget::frame(&self.surface, seat, data);
    }

    fn gesture_swipe_begin(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        event: &GestureSwipeBeginEvent,
    ) {
        PointerTarget::gesture_swipe_begin(&self.surface, seat, data, event);
    }

    fn gesture_swipe_update(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        event: &GestureSwipeUpdateEvent,
    ) {
        PointerTarget::gesture_swipe_update(&self.surface, seat, data, event);
    }

    fn gesture_swipe_end(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        event: &GestureSwipeEndEvent,
    ) {
        PointerTarget::gesture_swipe_end(&self.surface, seat, data, event);
    }

    fn gesture_pinch_begin(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        event: &GesturePinchBeginEvent,
    ) {
        PointerTarget::gesture_pinch_begin(&self.surface, seat, data, event);
    }

    fn gesture_pinch_update(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        event: &GesturePinchUpdateEvent,
    ) {
        PointerTarget::gesture_pinch_update(&self.surface, seat, data, event);
    }

    fn gesture_pinch_end(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        event: &GesturePinchEndEvent,
    ) {
        PointerTarget::gesture_pinch_end(&self.surface, seat, data, event);
    }

    fn gesture_hold_begin(
        &self,
        seat: &Seat<State>,
        data: &mut State,
        event: &GestureHoldBeginEvent,
    ) {
        PointerTarget::gesture_hold_begin(&self.surface, seat, data, event);
    }

    fn gesture_hold_end(&self, seat: &Seat<State>, data: &mut State, event: &GestureHoldEndEvent) {
        PointerTarget::gesture_hold_end(&self.surface, seat, data, event);
    }

    fn leave(&self, seat: &Seat<State>, data: &mut State, serial: Serial, time: InputTime) {
        PointerTarget::leave(&self.surface, seat, data, serial, time);
    }
}

impl DndFocus<State> for Scaled {
    type OfferData<S>
        = <WlSurface as DndFocus<State>>::OfferData<S>
    where
        S: Source;

    fn enter<S: Source>(
        &self,
        data: &mut State,
        dh: &DisplayHandle,
        source: Arc<S>,
        seat: &Seat<State>,
        location: Point<f64, Logical>,
        serial: &Serial,
    ) -> Option<Self::OfferData<S>> {
        let at = unscaled(location, self.scale);
        DndFocus::enter(&self.surface, data, dh, source, seat, at, serial)
    }

    fn motion<S: Source>(
        &self,
        data: &mut State,
        offer: Option<&mut Self::OfferData<S>>,
        seat: &Seat<State>,
        location: Point<f64, Logical>,
        time: InputTime,
    ) {
        let at = unscaled(location, self.scale);
        DndFocus::motion(&self.surface, data, offer, seat, at, time);
    }

    fn leave<S: Source>(
        &self,
        data: &mut State,
        offer: Option<&mut Self::OfferData<S>>,
        seat: &Seat<State>,
    ) {
        DndFocus::leave(&self.surface, data, offer, seat);
    }

    fn drop<S: Source>(
        &self,
        data: &mut State,
        offer: Option<&mut Self::OfferData<S>>,
        seat: &Seat<State>,
    ) {
        DndFocus::drop(&self.surface, data, offer, seat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_told_divided_by_the_scale() {
        let told = unscaled((300.0, 150.0).into(), 1.5);
        assert!((told.x - 200.0).abs() < 1e-9 && (told.y - 100.0).abs() < 1e-9);
    }

    #[test]
    fn a_scale_of_one_tells_the_place_as_it_is() {
        let at = Point::<f64, Logical>::from((12.25, 7.5));
        assert_eq!(unscaled(at, 1.0), at);
    }
}
