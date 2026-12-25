//! Drawing tablets (`zwp_tablet_v2`): a tablet is offered while it is plugged in, and what its
//! tools do (coming near, moving, pressing, the tip and the buttons) goes to the program under
//! them, in the place of the screen the tablet is part of. A tablet that is a screen (it says
//! which, as a touch panel does) turns with it; one that is not maps to the screen with the
//! keyboard. **A program that does not ask for tablets gets nothing from the pen**: it is not
//! made into a mouse.

use sysdeck_compositor::backend::input::{
    Device, DeviceCapability, Event, InputBackend, ProximityState, TabletToolButtonEvent,
    TabletToolEvent, TabletToolProximityEvent, TabletToolTipEvent, TabletToolTipState,
};
use sysdeck_compositor::input::tablet::tool::{
    AxisFrame, ButtonEvent, DownEvent, MotionEvent, ProximityInEvent, ProximityOutEvent, UpEvent,
};
use sysdeck_compositor::input::tablet::{TabletDescriptor, TabletSeatTrait};
use sysdeck_compositor::utils::SERIAL_COUNTER;

use crate::state::State;

/// What a tool says has changed: only that, and nothing for what the tool does not have.
#[derive(Debug, Default, PartialEq)]
pub struct Changed {
    pub pressure: Option<f64>,
    pub distance: Option<f64>,
    pub tilt: Option<(f64, f64)>,
    pub rotation: Option<f64>,
    pub slider: Option<f64>,
    /// Degrees and clicks of the wheel, if it moved.
    pub wheel: Option<(f64, i32)>,
}

impl Changed {
    pub fn of<B: InputBackend>(event: &impl TabletToolEvent<B>) -> Self {
        let wheel = (event.wheel_delta_discrete(), event.wheel_delta());
        Self {
            pressure: event.pressure_has_changed().then(|| event.pressure()),
            distance: event.distance_has_changed().then(|| event.distance()),
            tilt: event.tilt_has_changed().then(|| event.tilt()),
            rotation: event.rotation_has_changed().then(|| event.rotation()),
            slider: event.slider_has_changed().then(|| event.slider_position()),
            wheel: (wheel.0 != 0 || wheel.1 != 0.0).then_some((wheel.1, wheel.0)),
        }
    }

    /// As the program is told: one value for each that changed.
    pub fn frame(&self) -> AxisFrame {
        let mut frame = AxisFrame::new();
        if let Some(pressure) = self.pressure {
            frame = frame.pressure(pressure);
        }
        if let Some(distance) = self.distance {
            frame = frame.distance(distance);
        }
        if let Some((x, y)) = self.tilt {
            frame = frame.tilt(x, y);
        }
        if let Some(rotation) = self.rotation {
            frame = frame.rotation(rotation);
        }
        if let Some(slider) = self.slider {
            frame = frame.slider(slider);
        }
        if let Some((degrees, clicks)) = self.wheel {
            frame = frame.wheel(degrees, clicks);
        }
        frame
    }
}

/// What a tool says has changed, as the program is told.
fn axes<B: InputBackend>(event: &impl TabletToolEvent<B>) -> AxisFrame {
    Changed::of::<B>(event).frame()
}

impl State {
    /// A tablet came: it is offered to the programs as long as it is there.
    pub fn tablet_added(&mut self, device: &impl Device) {
        if device.has_capability(DeviceCapability::TabletTool) {
            self.seat
                .tablet_seat()
                .add_tablet(&TabletDescriptor::from(device));
        }
    }

    pub fn tablet_removed(&mut self, device: &impl Device) {
        if device.has_capability(DeviceCapability::TabletTool) {
            self.seat
                .tablet_seat()
                .remove_tablet(&TabletDescriptor::from(device));
        }
    }

    /// Where a tool is on the desktop: a tablet that is a screen turns with it.
    fn tool_at<B: InputBackend>(
        &self,
        event: &impl TabletToolEvent<B>,
    ) -> Option<sysdeck_compositor::utils::Point<f64, sysdeck_compositor::utils::Logical>> {
        let is_screen = self.panels.screen_of(&event.device().id()).is_some();
        self.touched::<B>(event, is_screen)
    }

    pub fn tablet_proximity<B: InputBackend>(&mut self, event: &B::TabletToolProximityEvent) {
        let Some(at) = self.tool_at::<B>(event) else {
            return;
        };
        let seat = self.seat.tablet_seat();
        let descriptor = event.tool();
        let tool = match seat.get_tool(&descriptor) {
            Some(tool) => tool,
            None => seat.add_tool(&descriptor),
        };
        let serial = SERIAL_COUNTER.next_serial();
        match event.state() {
            ProximityState::In => {
                let tablet = seat.get_tablet(&TabletDescriptor::from(&event.device()));
                let Some(tablet) = tablet else {
                    return;
                };
                let coming = ProximityInEvent {
                    location: at,
                    axis: Some(axes::<B>(event)),
                    serial,
                    time: event.time(),
                };
                tool.proximity_in(self, self.hit(at).surface, tablet, &coming);
            }
            ProximityState::Out => {
                let going = ProximityOutEvent {
                    serial,
                    time: event.time(),
                };
                tool.proximity_out(self, &going);
            }
        }
        tool.frame(self, event.time());
    }

    pub fn tablet_axis<B: InputBackend>(&mut self, event: &B::TabletToolAxisEvent) {
        let Some(at) = self.tool_at::<B>(event) else {
            return;
        };
        let Some(tool) = self.seat.tablet_seat().get_tool(&event.tool()) else {
            return;
        };
        let moved = MotionEvent {
            location: at,
            serial: SERIAL_COUNTER.next_serial(),
            time: event.time(),
        };
        tool.motion(self, self.hit(at).surface, &moved);
        tool.axis(self, axes::<B>(event));
        tool.frame(self, event.time());
    }

    pub fn tablet_tip<B: InputBackend>(&mut self, event: &B::TabletToolTipEvent) {
        let Some(tool) = self.seat.tablet_seat().get_tool(&event.tool()) else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        match event.tip_state() {
            TabletToolTipState::Down => {
                tool.down(
                    self,
                    &DownEvent {
                        serial,
                        time: event.time(),
                    },
                );
            }
            TabletToolTipState::Up => {
                tool.up(
                    self,
                    &UpEvent {
                        serial,
                        time: event.time(),
                    },
                );
            }
        }
        tool.frame(self, event.time());
    }

    pub fn tablet_button<B: InputBackend>(&mut self, event: &B::TabletToolButtonEvent) {
        let Some(tool) = self.seat.tablet_seat().get_tool(&event.tool()) else {
            return;
        };
        let pressed = ButtonEvent {
            serial: SERIAL_COUNTER.next_serial(),
            button: event.button(),
            state: event.button_state(),
            time: event.time(),
        };
        tool.button(self, &pressed);
        tool.frame(self, event.time());
    }
}

#[cfg(test)]
mod tests;
