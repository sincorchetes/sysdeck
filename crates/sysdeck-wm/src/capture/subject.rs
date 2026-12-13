//! What a session of capture looks at: a screen, or a window. A window is seen as it is drawn
//! by the program, in the pixels of the screen it is on, and only it: nothing of what is around.

use smithay::output::Output;
use smithay::utils::{Logical, Point, Size};
use smithay::wayland::foreign_toplevel_list::ForeignToplevelWeakHandle;
use smithay::wayland::image_capture_source::ImageCaptureSource;
use sysdeck_wm_tree::WindowId;

use super::output_of;
use crate::state::State;

/// The most pixels a side of a picture of a window may have.
const LARGEST: f64 = 16_384.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Screen(Output),
    Window(WindowId),
}

/// What a source was made of, if it is still there.
pub fn subject_of(state: &State, source: &ImageCaptureSource) -> Option<Subject> {
    if let Some(output) = output_of(source) {
        return Some(Subject::Screen(output));
    }
    let handle = source
        .user_data()
        .get::<ForeignToplevelWeakHandle>()?
        .upgrade()?;
    state.toplevels.window_of(&handle).map(Subject::Window)
}

/// The pixels of a picture of a window whose size, as the program says, is `logical`, on a
/// screen with this scale. Nothing for a window with no size.
pub fn window_pixels(logical: (i32, i32), scale: f64) -> Option<(i32, i32)> {
    let side = |length: i32| {
        let pixels = (f64::from(length) * scale).round();
        // The cast of a float is saturating, and the value is held to what a picture can be.
        (pixels >= 1.0).then(|| pixels.min(LARGEST) as i32)
    };
    Some((side(logical.0)?, side(logical.1)?))
}

impl State {
    /// The screen a subject is seen on and the size of its pictures, in pixels.
    pub fn subject_pixels(&self, subject: &Subject) -> Option<(Output, (i32, i32))> {
        match subject {
            Subject::Screen(output) => {
                let mode = output.current_mode()?;
                Some((output.clone(), (mode.size.w, mode.size.h)))
            }
            Subject::Window(id) => {
                let window = self.windows.get(id)?;
                let output = self.output_of_window(*id)?.clone();
                let size = window.geometry().size;
                let scale = output.current_scale().fractional_scale();
                Some((output, window_pixels((size.w, size.h), scale)?))
            }
        }
    }
}

/// Where the pointer is in a window: counted from the corner of its geometry, in logical pixels.
/// Nothing if it is not over it.
pub fn pointer_in_window(
    pointer: Point<f64, Logical>,
    origin: Point<i32, Logical>,
    size: Size<i32, Logical>,
) -> Option<Point<f64, Logical>> {
    // Places on a screen: these cannot overflow.
    #[allow(clippy::arithmetic_side_effects)]
    let inside = pointer - origin.to_f64();
    let over = |at: f64, length: i32| at >= 0.0 && at < f64::from(length);
    (over(inside.x, size.w) && over(inside.y, size.h)).then_some(inside)
}
