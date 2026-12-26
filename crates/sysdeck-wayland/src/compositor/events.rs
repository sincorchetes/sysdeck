// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor says of a surface, turned into what the program is told.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, PoisonError};

use wayland_client::protocol::{
    wl_callback::{self, WlCallback},
    wl_compositor::WlCompositor,
    wl_output::WlOutput,
    wl_region::WlRegion,
    wl_surface::{self, WlSurface},
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

use super::{CompositorEvents, CompositorHandler};
use crate::output::OutputData;

/// The most screens that are kept of those that a surface is on: more is no surface that anybody has.
pub const MOST_ENTERED: usize = 16;

/// The user data of a surface: the scale it was told, and the screens it is on.
pub struct SurfaceData {
    scale: AtomicI32,
    /// The compositor said the scale that suits it (version 6): the screens are not looked at.
    preferred: AtomicBool,
    entered: Mutex<Vec<WlOutput>>,
}

impl Default for SurfaceData {
    fn default() -> Self {
        Self {
            scale: AtomicI32::new(1),
            preferred: AtomicBool::new(false),
            entered: Mutex::default(),
        }
    }
}

impl SurfaceData {
    /// Takes `scale` as the one told. Whether it is another one than before.
    fn told(&self, scale: i32) -> bool {
        self.scale.swap(scale.max(1), Ordering::AcqRel) != scale.max(1)
    }

    fn move_to(&self, output: &WlOutput, enters: bool) -> Option<i32> {
        let mut entered = self.entered.lock().unwrap_or_else(PoisonError::into_inner);
        if enters {
            if entered.len() < MOST_ENTERED && !entered.contains(output) {
                entered.push(output.clone());
            }
        } else {
            entered.retain(|known| known != output);
        }
        // The biggest scale of the screens that it is on, if it is on any.
        entered
            .iter()
            .filter_map(|output| output.data::<OutputData>()?.current())
            .map(|info| info.scale)
            .max()
    }
}

impl<D> Dispatch<WlSurface, SurfaceData, D> for CompositorEvents
where
    D: Dispatch<WlSurface, SurfaceData> + CompositorHandler,
{
    fn event(
        state: &mut D,
        surface: &WlSurface,
        event: wl_surface::Event,
        data: &SurfaceData,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use wl_surface::Event;
        let scale = match event {
            Event::PreferredBufferScale { factor } => {
                data.preferred.store(true, Ordering::Release);
                Some(factor)
            }
            Event::Enter { output } if !data.preferred.load(Ordering::Acquire) => {
                data.move_to(&output, true)
            }
            Event::Leave { output } if !data.preferred.load(Ordering::Acquire) => {
                data.move_to(&output, false)
            }
            _ => None,
        };
        if let Some(scale) = scale
            && data.told(scale)
        {
            state.scale_factor_changed(surface, scale.max(1));
        }
    }
}

impl<D> Dispatch<WlCallback, WlSurface, D> for CompositorEvents
where
    D: Dispatch<WlCallback, WlSurface> + CompositorHandler,
{
    fn event(
        state: &mut D,
        _: &WlCallback,
        event: wl_callback::Event,
        surface: &WlSurface,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        if let wl_callback::Event::Done { callback_data } = event {
            state.frame(surface, callback_data);
        }
    }
}

macro_rules! without_events {
    ($($proxy:ty),+ $(,)?) => {$(
        impl<D> Dispatch<$proxy, (), D> for CompositorEvents
        where
            D: Dispatch<$proxy, ()>,
        {
            fn event(
                _: &mut D,
                _: &$proxy,
                _: <$proxy as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<D>,
            ) {
            }
        }
    )+};
}

// The compositor and the regions have no events.
without_events!(WlCompositor, WlRegion);
