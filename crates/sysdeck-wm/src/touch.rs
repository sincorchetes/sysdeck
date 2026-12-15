//! A touch screen: each touch goes to what is under it, on the screen the panel is part of, as
//! that screen is turned. The panel is built one way, whatever the screen shows, so a touch is
//! turned the other way to find what it touches: the screen draws with the inverse of its
//! transform (as `DrmCompositor` does), so the touch is found with the transform itself.

use smithay::backend::input::{
    AbsolutePositionEvent, Device, DeviceCapability, Event, InputBackend, TouchEvent,
};
use smithay::input::touch::{DownEvent, MotionEvent, UpEvent};
use smithay::output::Output;
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Size, Transform};
use sysdeck_monitors::is_built_in;

use crate::state::State;

/// Where a touch falls on the desktop. `at` is where it is on the panel, from 0 to 1 each way
/// as the panel is built; the screen shows its contents turned by `transform` and takes `area`.
pub fn on_screen(
    at: (f64, f64),
    transform: Transform,
    area: Rectangle<i32, Logical>,
) -> Point<f64, Logical> {
    let unit = Size::<f64, Logical>::from((1.0, 1.0));
    let at = Point::<f64, Logical>::from((at.0.clamp(0.0, 1.0), at.1.clamp(0.0, 1.0)));
    let turned = transform.transform_point_in(at, &unit);
    // Places on a screen, in logical pixels: these sums cannot overflow.
    #[allow(clippy::arithmetic_side_effects)]
    {
        Point::from((
            f64::from(area.loc.x) + turned.x * f64::from(area.size.w),
            f64::from(area.loc.y) + turned.y * f64::from(area.size.h),
        ))
    }
}

/// What the seat does about touch when a touch screen comes or goes.
#[derive(Debug, PartialEq, Eq)]
pub enum Offer {
    Start,
    Stop,
    Keep,
}

/// How many touch screens there are after one came or went, and what that means for the seat:
/// it offers touch from the first and stops at the last, and a screen that goes when none was
/// counted changes nothing.
pub fn counted(count: usize, came: bool) -> (usize, Offer) {
    match (came, count) {
        (true, 0) => (1, Offer::Start),
        (true, now) => (now.saturating_add(1), Offer::Keep),
        (false, 0) => (0, Offer::Keep),
        (false, 1) => (0, Offer::Stop),
        (false, now) => (now.saturating_sub(1), Offer::Keep),
    }
}

impl State {
    /// A device came or went: with the first touch screen the seat offers touch, which programs
    /// take as a sign to show what is meant for fingers, and with the last it stops.
    fn touch_device_changed(&mut self, device: &impl Device, came: bool) {
        if !device.has_capability(DeviceCapability::Touch) {
            return;
        }
        let (count, offer) = counted(self.touch_screens, came);
        self.touch_screens = count;
        match offer {
            Offer::Start => {
                self.seat.add_touch();
            }
            Offer::Stop => self.seat.remove_touch(),
            Offer::Keep => {}
        }
    }

    pub fn touch_device_added(&mut self, device: &impl Device) {
        self.touch_device_changed(device, true);
    }

    pub fn touch_device_removed(&mut self, device: &impl Device) {
        self.touch_device_changed(device, false);
    }

    /// The screen a touch panel belongs to: the one built into the computer, which is where a
    /// panel is; if there is none, the one with the keyboard.
    fn touch_screen(&self) -> Option<&Output> {
        let built_in = self
            .screen_ids()
            .into_iter()
            .filter_map(|id| self.output(id))
            .find(|output| is_built_in(&output.name()));
        built_in.or_else(|| self.current_output())
    }

    /// Where a touch is on the desktop, if there is a screen for it.
    fn touched<B: InputBackend>(
        &self,
        event: &impl AbsolutePositionEvent<B>,
    ) -> Option<Point<f64, Logical>> {
        let output = self.touch_screen()?;
        let area = self.space.output_geometry(output)?;
        Some(on_screen(
            (event.x(), event.y()),
            output.current_transform(),
            area,
        ))
    }

    pub fn touch_down<B: InputBackend>(&mut self, event: &B::TouchDownEvent) {
        let (Some(touch), Some(at)) = (self.seat.get_touch(), self.touched::<B>(event)) else {
            return;
        };
        let hit = self.hit(at);
        self.focus_hit(hit.window, at);
        let down = DownEvent {
            slot: event.slot(),
            location: at,
            serial: SERIAL_COUNTER.next_serial(),
            time: event.time(),
        };
        touch.down(self, hit.surface, &down);
    }

    pub fn touch_motion<B: InputBackend>(&mut self, event: &B::TouchMotionEvent) {
        let (Some(touch), Some(at)) = (self.seat.get_touch(), self.touched::<B>(event)) else {
            return;
        };
        let motion = MotionEvent {
            slot: event.slot(),
            location: at,
            time: event.time(),
        };
        touch.motion(self, self.hit(at).surface, &motion);
    }

    pub fn touch_up<B: InputBackend>(&mut self, event: &B::TouchUpEvent) {
        let Some(touch) = self.seat.get_touch() else {
            return;
        };
        let up = UpEvent {
            slot: event.slot(),
            serial: SERIAL_COUNTER.next_serial(),
            time: event.time(),
        };
        touch.up(self, &up);
    }

    pub fn touch_frame(&mut self) {
        if let Some(touch) = self.seat.get_touch() {
            touch.frame(self);
        }
    }

    pub fn touch_cancel(&mut self) {
        if let Some(touch) = self.seat.get_touch() {
            touch.cancel(self);
        }
    }
}

#[cfg(test)]
mod tests;
