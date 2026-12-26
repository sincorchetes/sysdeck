// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor of the test, in this process: it answers the color protocol over a socket pair and
//! tells the test what it was asked.

use std::sync::Mutex;
use std::sync::mpsc::Sender;

use wayland_protocols::wp::color_management::v1::server::{
    wp_color_management_output_v1::{self as output, WpColorManagementOutputV1 as Output},
    wp_color_management_surface_feedback_v1::{
        self as feedback, WpColorManagementSurfaceFeedbackV1 as Feedback,
    },
    wp_color_management_surface_v1::{self as surface, WpColorManagementSurfaceV1 as Surface},
    wp_color_manager_v1::{
        self as manager, Feature, Primaries, RenderIntent, TransferFunction,
        WpColorManagerV1 as Manager,
    },
    wp_image_description_creator_params_v1::{
        self as params, WpImageDescriptionCreatorParamsV1 as Params,
    },
    wp_image_description_info_v1::WpImageDescriptionInfoV1 as Information,
    wp_image_description_v1::{self as description, Cause, WpImageDescriptionV1 as Description},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

/// What the compositor saw.
#[derive(Debug, PartialEq, Eq)]
pub enum Seen {
    /// A description was put on a surface: its primaries and curve, and the intent.
    Set(Primaries, TransferFunction, RenderIntent),
    Unset,
    SurfaceObjectDestroyed,
    FeedbackDestroyed,
    OutputDestroyed,
}

/// What a description says, and whether it was made to fail.
pub struct Said {
    pub primaries: Primaries,
    pub transfer: TransferFunction,
}

#[derive(Default)]
pub struct Made(Mutex<(Option<Primaries>, Option<TransferFunction>)>);

pub struct Compositor {
    pub seen: Sender<Seen>,
    /// Descriptions whose information is to be closed once the request that made it is over: the
    /// last event destroys the object, and one that is not made yet cannot be.
    pub later: Vec<Information>,
    /// Whether the screen was already told to have changed.
    pub changed: bool,
}

const PREFERRED: Said = Said {
    primaries: Primaries::Bt2020,
    transfer: TransferFunction::St2084Pq,
};
const OUTPUT: Said = Said {
    primaries: Primaries::Srgb,
    transfer: TransferFunction::Gamma22,
};

fn ready(made: &Description) {
    made.ready2(0, 1);
}

impl GlobalDispatch<Manager, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<Manager>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let manager = data.init(new, ());
        manager.supported_intent(RenderIntent::Perceptual);
        manager.supported_feature(Feature::Parametric);
        for primaries in [Primaries::Srgb, Primaries::Bt2020, Primaries::Srgb] {
            manager.supported_primaries_named(primaries);
        }
        manager.supported_tf_named(TransferFunction::Gamma22);
        manager.supported_tf_named(TransferFunction::St2084Pq);
        manager.done();
    }
}

impl Dispatch<Manager, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            manager::Request::GetSurface { id, .. } => {
                data.init(id, ());
            }
            manager::Request::GetOutput { id, .. } => {
                data.init(id, ());
            }
            manager::Request::GetSurfaceFeedback { id, .. } => {
                data.init(id, ()).preferred_changed2(0, 1);
            }
            manager::Request::CreateParametricCreator { obj } => {
                data.init(obj, Made::default());
            }
            _ => {}
        }
    }
}

impl Dispatch<Surface, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Surface,
        request: surface::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let seen = match request {
            surface::Request::SetImageDescription {
                image_description,
                render_intent,
            } => {
                let Some(said) = image_description.data::<Said>() else {
                    return;
                };
                let Ok(intent) = render_intent.into_result() else {
                    return;
                };
                Seen::Set(said.primaries, said.transfer, intent)
            }
            surface::Request::UnsetImageDescription => Seen::Unset,
            surface::Request::Destroy => Seen::SurfaceObjectDestroyed,
            _ => return,
        };
        state.seen.send(seen).unwrap();
    }
}

impl Dispatch<Params, Made> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Params,
        request: params::Request,
        made: &Made,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let mut made = made.0.lock().unwrap();
        match request {
            params::Request::SetPrimariesNamed { primaries } => {
                made.0 = primaries.into_result().ok()
            }
            params::Request::SetTfNamed { tf } => made.1 = tf.into_result().ok(),
            params::Request::Create { image_description } => {
                let (Some(primaries), Some(transfer)) = *made else {
                    return;
                };
                // The curve of HDR is the one that this compositor cannot make.
                if transfer == TransferFunction::St2084Pq {
                    let failed = data.init(
                        image_description,
                        Said {
                            primaries,
                            transfer,
                        },
                    );
                    failed.failed(Cause::Unsupported, "no HDR here".into());
                } else {
                    ready(&data.init(
                        image_description,
                        Said {
                            primaries,
                            transfer,
                        },
                    ));
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<Feedback, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Feedback,
        request: feedback::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            feedback::Request::GetPreferred { image_description } => {
                ready(&data.init(image_description, PREFERRED));
            }
            feedback::Request::Destroy => state.seen.send(Seen::FeedbackDestroyed).unwrap(),
            _ => {}
        }
    }
}

impl Dispatch<Output, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        output: &Output,
        request: output::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            output::Request::GetImageDescription { image_description } => {
                ready(&data.init(image_description, OUTPUT));
                // The screen changes once, right after it was first described.
                if !std::mem::replace(&mut state.changed, true) {
                    output.image_description_changed();
                }
            }
            output::Request::Destroy => state.seen.send(Seen::OutputDestroyed).unwrap(),
            _ => {}
        }
    }
}

impl Dispatch<Description, Said> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Description,
        request: description::Request,
        said: &Said,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let description::Request::GetInformation { information } = request {
            let info = data.init(information, ());
            info.primaries_named(said.primaries);
            info.tf_named(said.transfer);
            info.luminances(50, 1000, 203);
            state.later.push(info);
        }
    }
}

impl Dispatch<Information, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Information,
        _: <Information as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}
