// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `wp_color_management_v1`: to say what colors a surface is drawn in, and to read what the screen a
//! surface is on shows (`docs/design/color.md`, "The client side").
//!
//! Only what the compositor of sysdeck announces is used: descriptions made of **named** primaries and
//! transfer functions with the perceptual intent. ICC files are neither sent nor read, and a
//! description that the compositor gives by an ICC file or by coordinates is told as `None` in the
//! part that is not named.

mod data;
mod dispatch;
mod handler;
mod types;

pub use data::{Info, ManagerData, Query, Watch};
pub use handler::ColorHandler;
pub use types::{
    Description, Failure, Luminance, Primaries, Refused, Subject, Supported, TransferFunction,
};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use wayland_client::{Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::color_management::v1::client::{
    wp_color_management_output_v1::WpColorManagementOutputV1,
    wp_color_management_surface_feedback_v1::WpColorManagementSurfaceFeedbackV1,
    wp_color_management_surface_v1::WpColorManagementSurfaceV1,
    wp_color_manager_v1::WpColorManagerV1,
    wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1,
    wp_image_description_v1::WpImageDescriptionV1,
};

/// The versions of the protocol that are used: 1 has `ready`, 2 adds `ready2` and the identities.
const VERSIONS: std::ops::RangeInclusive<u32> = 1..=2;

/// The manager of color of the compositor.
pub struct ColorState {
    manager: WpColorManagerV1,
}

impl ColorState {
    /// Binds the manager. What the compositor supports arrives with the first round trip
    /// (`ColorHandler::supported`, and `supported()` after it).
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<WpColorManagerV1, ManagerData> + 'static,
    {
        let manager = globals.bind(queue, VERSIONS, ManagerData::default())?;
        Ok(Self { manager })
    }

    /// What the compositor supports, once it has said it all.
    pub fn supported(&self) -> Option<Supported> {
        self.manager.data::<ManagerData>()?.known()
    }

    /// The color of a surface: what it is drawn in is told with `SurfaceColor::set`. The compositor
    /// answers with a protocol error if the surface has one already.
    pub fn surface<D>(&self, surface: &WlSurface, queue: &QueueHandle<D>) -> SurfaceColor
    where
        D: Dispatch<WpColorManagementSurfaceV1, ()> + 'static,
    {
        SurfaceColor {
            manager: self.manager.clone(),
            object: self.manager.get_surface(surface, queue, ()),
        }
    }

    /// Follows what the compositor prefers for a surface: each time it changes, `described` is called
    /// with `Subject::Preferred` and `tag`.
    pub fn follow_surface<D>(
        &self,
        surface: &WlSurface,
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> SurfaceFollow
    where
        D: ColorHandler + Dispatch<WpColorManagementSurfaceFeedbackV1, Watch<D::Tag>> + 'static,
    {
        SurfaceFollow(
            self.manager
                .get_surface_feedback(surface, queue, Watch::new(tag)),
        )
    }

    /// Follows what an output shows: it is told now, and again each time it changes, as
    /// `Subject::Output`.
    pub fn follow_output<D>(
        &self,
        output: &WlOutput,
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> OutputFollow
    where
        D: ColorHandler
            + Dispatch<WpColorManagementOutputV1, Watch<D::Tag>>
            + Dispatch<WpImageDescriptionV1, Query<D::Tag>>
            + 'static,
    {
        let object = self.manager.get_output(output, queue, Watch::new(tag));
        dispatch::ask_output(&object, queue);
        OutputFollow(object)
    }
}

/// The color of one surface. Dropping it takes the description off the surface.
pub struct SurfaceColor {
    manager: WpColorManagerV1,
    object: WpColorManagementSurfaceV1,
}

impl SurfaceColor {
    /// Says that the surface is drawn in these named primaries and this transfer function. It takes
    /// effect with the next commit of the surface; a compositor that cannot make it says so with
    /// `ColorHandler::failed`.
    pub fn set<D>(
        &self,
        (primaries, transfer): (Primaries, TransferFunction),
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> Result<(), Refused>
    where
        D: ColorHandler
            + Dispatch<WpImageDescriptionCreatorParamsV1, ()>
            + Dispatch<WpImageDescriptionV1, Query<D::Tag>>
            + 'static,
    {
        let supported = self
            .manager
            .data::<ManagerData>()
            .and_then(ManagerData::known)
            .ok_or(Refused::NotKnown)?;
        if !supported.takes(primaries, transfer) {
            return Err(Refused::Unsupported);
        }
        let creator = self.manager.create_parametric_creator(queue, ());
        creator.set_primaries_named(primaries);
        creator.set_tf_named(transfer);
        creator.create(queue, Query::to_set(tag, self.object.clone()));
        Ok(())
    }

    /// Takes the description off the surface, which goes back to saying nothing of its color.
    pub fn unset(&self) {
        self.object.unset_image_description();
    }
}

impl Drop for SurfaceColor {
    fn drop(&mut self) {
        self.object.destroy();
    }
}

/// What follows the preferred description of a surface. Dropping it stops.
pub struct SurfaceFollow(WpColorManagementSurfaceFeedbackV1);

impl Drop for SurfaceFollow {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

/// What follows the description of an output. Dropping it stops.
pub struct OutputFollow(WpColorManagementOutputV1);

impl Drop for OutputFollow {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

#[cfg(test)]
mod tests;
