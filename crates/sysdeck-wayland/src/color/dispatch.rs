// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor says, turned into what the program is told.

use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::color_management::v1::client::{
    wp_color_management_output_v1::{self, WpColorManagementOutputV1},
    wp_color_management_surface_feedback_v1::{self, WpColorManagementSurfaceFeedbackV1},
    wp_color_management_surface_v1::WpColorManagementSurfaceV1,
    wp_color_manager_v1::{self, Feature, RenderIntent, WpColorManagerV1},
    wp_image_description_creator_params_v1::WpImageDescriptionCreatorParamsV1,
    wp_image_description_info_v1::{self, WpImageDescriptionInfoV1},
    wp_image_description_v1::{self, Cause, WpImageDescriptionV1},
};

use super::ColorState;
use super::data::{Info, ManagerData, Query, Then, Watch};
use super::handler::ColorHandler;
use super::types::{Failure, Luminance, MOST_NAMES, Subject};

/// Asks for the description of an output, if its watch has a place left.
pub(super) fn ask_output<D>(output: &WpColorManagementOutputV1, queue: &QueueHandle<D>)
where
    D: ColorHandler + Dispatch<WpImageDescriptionV1, Query<D::Tag>> + 'static,
{
    let query = output
        .data::<Watch<D::Tag>>()
        .and_then(|watch| watch.ask(Subject::Output));
    if let Some(query) = query {
        output.get_image_description(queue, query);
    }
}

pub(super) fn push_once<V: PartialEq>(list: &mut Vec<V>, value: V) {
    if list.len() < MOST_NAMES && !list.contains(&value) {
        list.push(value);
    }
}

impl<D> Dispatch<WpColorManagerV1, ManagerData, D> for ColorState
where
    D: Dispatch<WpColorManagerV1, ManagerData> + ColorHandler,
{
    fn event(
        state: &mut D,
        _: &WpColorManagerV1,
        event: wp_color_manager_v1::Event,
        data: &ManagerData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use wp_color_manager_v1::Event;
        match event {
            Event::SupportedIntent {
                render_intent: WEnum::Value(RenderIntent::Perceptual),
            } => data.arrive(|supported| supported.perceptual = true),
            Event::SupportedFeature {
                feature: WEnum::Value(Feature::Parametric),
            } => data.arrive(|supported| supported.parametric = true),
            Event::SupportedPrimariesNamed {
                primaries: WEnum::Value(primaries),
            } => data.arrive(|supported| push_once(&mut supported.primaries, primaries)),
            Event::SupportedTfNamed {
                tf: WEnum::Value(transfer),
            } => data.arrive(|supported| push_once(&mut supported.transfers, transfer)),
            Event::Done => state.supported(data.complete()),
            _ => {}
        }
    }
}

/// The objects that only receive requests: they have no events.
macro_rules! says_nothing {
    ($interface:ty) => {
        impl<D: Dispatch<$interface, ()>> Dispatch<$interface, (), D> for ColorState {
            fn event(
                _: &mut D,
                _: &$interface,
                _: <$interface as wayland_client::Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<D>,
            ) {
            }
        }
    };
}
says_nothing!(WpColorManagementSurfaceV1);
says_nothing!(WpImageDescriptionCreatorParamsV1);

impl<D> Dispatch<WpColorManagementSurfaceFeedbackV1, Watch<D::Tag>, D> for ColorState
where
    D: ColorHandler
        + Dispatch<WpColorManagementSurfaceFeedbackV1, Watch<D::Tag>>
        + Dispatch<WpImageDescriptionV1, Query<D::Tag>>
        + 'static,
{
    fn event(
        _: &mut D,
        feedback: &WpColorManagementSurfaceFeedbackV1,
        event: wp_color_management_surface_feedback_v1::Event,
        watch: &Watch<D::Tag>,
        _: &Connection,
        queue: &QueueHandle<D>,
    ) {
        use wp_color_management_surface_feedback_v1::Event;
        if matches!(
            event,
            Event::PreferredChanged { .. } | Event::PreferredChanged2 { .. }
        ) && let Some(query) = watch.ask(Subject::Preferred)
        {
            feedback.get_preferred(queue, query);
        }
    }
}

impl<D> Dispatch<WpColorManagementOutputV1, Watch<D::Tag>, D> for ColorState
where
    D: ColorHandler
        + Dispatch<WpColorManagementOutputV1, Watch<D::Tag>>
        + Dispatch<WpImageDescriptionV1, Query<D::Tag>>
        + 'static,
{
    fn event(
        _: &mut D,
        output: &WpColorManagementOutputV1,
        event: wp_color_management_output_v1::Event,
        _: &Watch<D::Tag>,
        _: &Connection,
        queue: &QueueHandle<D>,
    ) {
        if matches!(
            event,
            wp_color_management_output_v1::Event::ImageDescriptionChanged
        ) {
            ask_output(output, queue);
        }
    }
}

pub(super) fn failure_of(cause: WEnum<Cause>) -> Failure {
    match cause {
        WEnum::Value(Cause::Unsupported | Cause::LowVersion) => Failure::Unsupported,
        WEnum::Value(Cause::OperatingSystem) => Failure::System,
        WEnum::Value(Cause::NoOutput) => Failure::NoOutput,
        _ => Failure::Other,
    }
}

impl<D> Dispatch<WpImageDescriptionV1, Query<D::Tag>, D> for ColorState
where
    D: ColorHandler
        + Dispatch<WpImageDescriptionV1, Query<D::Tag>>
        + Dispatch<WpImageDescriptionInfoV1, Info<D::Tag>>
        + 'static,
{
    fn event(
        state: &mut D,
        description: &WpImageDescriptionV1,
        event: wp_image_description_v1::Event,
        query: &Query<D::Tag>,
        _: &Connection,
        queue: &QueueHandle<D>,
    ) {
        use wp_image_description_v1::Event;
        match event {
            Event::Failed { cause, .. } => {
                state.failed(&query.tag, query.subject, failure_of(cause));
                description.destroy();
            }
            Event::Ready { .. } | Event::Ready2 { .. } => match &query.then {
                Then::Read => {
                    let info = Info::new(query.tag.clone(), query.subject);
                    description.get_information(queue, info);
                    description.destroy();
                }
                Then::SetOn(surface) => {
                    surface.set_image_description(description, RenderIntent::Perceptual);
                    description.destroy();
                }
            },
            _ => {}
        }
    }
}

impl<D> Dispatch<WpImageDescriptionInfoV1, Info<D::Tag>, D> for ColorState
where
    D: ColorHandler + Dispatch<WpImageDescriptionInfoV1, Info<D::Tag>>,
{
    fn event(
        state: &mut D,
        _: &WpImageDescriptionInfoV1,
        event: wp_image_description_info_v1::Event,
        info: &Info<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use wp_image_description_info_v1::Event;
        match event {
            Event::PrimariesNamed {
                primaries: WEnum::Value(primaries),
            } => info.say(|said| said.primaries = Some(primaries)),
            Event::TfNamed {
                tf: WEnum::Value(transfer),
            } => info.say(|said| said.transfer = Some(transfer)),
            Event::Luminances {
                min_lum,
                max_lum,
                reference_lum,
            } => info.say(|said| {
                said.luminance = Some(Luminance {
                    min: min_lum,
                    max: max_lum,
                    reference: reference_lum,
                });
            }),
            Event::Done => state.described(&info.tag, info.subject, info.said()),
            _ => {}
        }
    }
}
