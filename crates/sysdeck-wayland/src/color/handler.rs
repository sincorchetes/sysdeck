// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a program implements to be told of color.

use super::types::{Description, Failure, Subject, Supported};

/// The program that is told. `Tag` is what the program calls a watch by (an output, a window): it comes
/// back with each answer, so no table of objects is needed.
pub trait ColorHandler: Sized {
    type Tag: Clone + Send + Sync + 'static;

    /// The compositor said everything it supports.
    fn supported(&mut self, supported: Supported);

    /// A description that was asked for is here.
    fn described(&mut self, tag: &Self::Tag, subject: Subject, description: Description);

    /// A description that was asked for could not be made.
    fn failed(&mut self, tag: &Self::Tag, subject: Subject, failure: Failure);
}

/// Makes a program the one that `ColorState` talks to: `delegate_color!(State, tag: Tag)`.
#[macro_export]
macro_rules! delegate_color {
    ($state:ty, tag: $tag:ty) => {
        $crate::delegate_color!(@one $state, wp_color_manager_v1::WpColorManagerV1, $crate::color::ManagerData);
        $crate::delegate_color!(@one $state, wp_color_management_surface_v1::WpColorManagementSurfaceV1, ());
        $crate::delegate_color!(@one $state, wp_color_management_surface_feedback_v1::WpColorManagementSurfaceFeedbackV1, $crate::color::Watch<$tag>);
        $crate::delegate_color!(@one $state, wp_color_management_output_v1::WpColorManagementOutputV1, $crate::color::Watch<$tag>);
        $crate::delegate_color!(@one $state, wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1, ());
        $crate::delegate_color!(@one $state, wp_image_description_v1::WpImageDescriptionV1, $crate::color::Query<$tag>);
        $crate::delegate_color!(@one $state, wp_image_description_info_v1::WpImageDescriptionInfoV1, $crate::color::Info<$tag>);
    };
    (@one $state:ty, $module:ident :: $interface:ident, $data:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::wp::color_management::v1::client::$module::$interface: $data
        ] => $crate::color::ColorState);
    };
}
