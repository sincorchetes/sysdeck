//! What a monitor that is driven says of itself to the programs: its `wl_output`.

use sysdeck_compositor::output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel};
use sysdeck_compositor::utils::Transform;

use super::connectors::Plugged;
use crate::color_management::describe_screen;

pub fn described(new: &Plugged) -> Output {
    let (width, height) = new.info.size().unwrap_or((0, 0));
    let side = |millimeters: u32| i32::try_from(millimeters).unwrap_or(0);
    let output = Output::new(
        new.name.clone(),
        PhysicalProperties {
            size: (side(width), side(height)).into(),
            subpixel: Subpixel::Unknown,
            make: "unknown".into(),
            model: "unknown".into(),
            serial_number: String::new(),
        },
    );
    let mode = OutputMode::from(new.mode);
    output.change_current_state(Some(mode), None, None, Some((0, 0).into()));
    output.set_preferred(mode);
    set_scale(&output, new.scale);
    set_rotation(&output, new.wish.rotation);
    describe_screen(&output, new.display.as_ref());
    output
}

/// Turns what a screen shows, in degrees counter-clockwise as `wl_output` counts them.
pub fn set_rotation(output: &Output, degrees: Option<u16>) {
    let transform = match degrees {
        Some(90) => Transform::_90,
        Some(180) => Transform::_180,
        Some(270) => Transform::_270,
        _ => Transform::Normal,
    };
    if output.current_transform() != transform {
        output.change_current_state(None, Some(transform), None, None);
    }
}

pub fn set_scale(output: &Output, percent: u16) {
    let scale = f64::from(percent) / 100.0;
    if output.current_scale().fractional_scale() != scale {
        output.change_current_state(None, None, Some(Scale::Fractional(scale)), None);
    }
}
