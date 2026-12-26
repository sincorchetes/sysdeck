// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a screen says, turned into what the program is told.

use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};

use super::data::{LONGEST_TEXT, Mode, OutputData};
use super::{Output, OutputEvents, OutputHandler};
use crate::text::cut;

impl<D> Dispatch<WlOutput, OutputData, D> for OutputEvents
where
    D: Dispatch<WlOutput, OutputData> + OutputHandler,
{
    fn event(
        state: &mut D,
        output: &WlOutput,
        event: wl_output::Event,
        data: &OutputData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use wl_output::Event;
        match event {
            Event::Geometry {
                x,
                y,
                physical_width,
                physical_height,
                make,
                model,
                transform,
                ..
            } => data.say(|info| {
                info.position = (x, y);
                info.physical_size = (physical_width, physical_height);
                info.make = cut(make, LONGEST_TEXT);
                info.model = cut(model, LONGEST_TEXT);
                if let WEnum::Value(transform) = transform {
                    info.transform = transform;
                }
            }),
            Event::Mode {
                flags,
                width,
                height,
                refresh,
            } => {
                // Only the mode that it is in: the list of all that it could be in is not kept.
                if matches!(flags, WEnum::Value(flags) if flags.contains(wl_output::Mode::Current))
                {
                    data.say(|info| {
                        info.mode = Some(Mode {
                            size: (width, height),
                            refresh,
                        });
                    });
                }
            }
            Event::Scale { factor } => data.say(|info| info.scale = factor.max(1)),
            Event::Name { name } => data.say(|info| info.name = Some(cut(name, LONGEST_TEXT))),
            Event::Description { description } => {
                data.say(|info| info.description = Some(cut(description, LONGEST_TEXT)));
            }
            Event::Done => {
                let output = Output(output.clone());
                if data.complete() {
                    state.new_output(&output);
                } else {
                    state.update_output(&output);
                }
            }
            _ => {}
        }
    }
}
