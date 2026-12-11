//! Choosing what to drive: the first monitor that is connected, at the mode it prefers.

use std::error::Error;

use smithay::backend::drm::{DrmDevice, DrmSurface};
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::drm::control::{Device, ModeTypeFlags, connector};
use smithay::reexports::wayland_server::DisplayHandle;

use crate::state::State;

pub fn first(
    drm: &mut DrmDevice,
    display: &DisplayHandle,
) -> Result<(DrmSurface, Output), Box<dyn Error>> {
    let resources = drm.resource_handles()?;
    let monitor = resources
        .connectors()
        .iter()
        .filter_map(|handle| drm.get_connector(*handle, true).ok())
        .find(|c| c.state() == connector::State::Connected && !c.modes().is_empty())
        .ok_or("no monitor is connected")?;
    let modes = monitor.modes();
    let mode = modes
        .iter()
        .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| modes.first())
        .copied()
        .ok_or("the monitor has no mode")?;
    let controller = monitor
        .encoders()
        .iter()
        .filter_map(|handle| drm.get_encoder(*handle).ok())
        .find_map(|encoder| {
            let possible = resources.filter_crtcs(encoder.possible_crtcs());
            possible.first().copied()
        })
        .ok_or("nothing can drive the monitor")?;
    let surface = drm.create_surface(controller, mode, &[monitor.handle()])?;

    let (width, height) = monitor.size().unwrap_or((0, 0));
    let output = Output::new(
        format!(
            "{}-{}",
            monitor.interface().as_str(),
            monitor.interface_id()
        ),
        PhysicalProperties {
            size: (
                i32::try_from(width).unwrap_or(0),
                i32::try_from(height).unwrap_or(0),
            )
                .into(),
            subpixel: Subpixel::Unknown,
            make: "unknown".into(),
            model: "unknown".into(),
            serial_number: String::new(),
        },
    );
    // The global lives as long as the compositor.
    output.create_global::<State>(display);
    let mode = Mode::from(mode);
    output.change_current_state(Some(mode), None, None, Some((0, 0).into()));
    output.set_preferred(mode);
    Ok((surface, output))
}
