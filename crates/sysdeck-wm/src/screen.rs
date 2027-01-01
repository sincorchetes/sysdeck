//! The screen: a window of the host while nested, or the monitor itself. What is drawn is the
//! same in both, and only when something changed.

use std::cell::Cell;
use std::collections::HashMap;
use std::env;
use std::error::Error;
use std::ptr;
use std::time::{Duration, Instant};

use sysdeck_compositor::backend::renderer::element::utils::select_dmabuf_feedback;
use sysdeck_compositor::backend::renderer::element::{
    RenderElementStates, default_primary_scanout_output_compare,
};

use sysdeck_compositor::backend::allocator::dmabuf::Dmabuf;
use sysdeck_compositor::backend::renderer::{Bind, ImportAll, ImportMem, Renderer};
use sysdeck_compositor::desktop::utils::{
    send_frames_surface_tree, surface_primary_scanout_output,
    update_surface_primary_scanout_output, with_surfaces_surface_tree,
};
use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::utils::{Clock, Monotonic};
use sysdeck_look::Rgb;

use crate::app::App;
use crate::color_management::{Target, undescribed_on};
use crate::color_policy::Draw;
use crate::monitors::{id_of, percent_of};
use crate::scaling::tell_scale;
use crate::state::State;
use crate::titles::Titles;

use dmabuf::SurfaceFeedback;
pub use dmabuf::render_node;
use elements::{Element, compose};
pub use latency::{Latency, Mark};
use nested::Nested;
pub use pace::Pace;
use solids::Solids;
use timings::Timings;
use tty::Cards;

mod candidate;
mod capture;
mod converted;
mod cursor;
mod dmabuf;
mod elements;
mod fate;
mod fitted;
mod formats_seen;
mod latency;
mod nested;
mod pace;
mod samples;
#[cfg(test)]
mod solid_tests;
mod solids;
mod syncobj;
mod theme;
mod timings;
mod tty;

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// What draws a frame: the renderer of a card, or one that draws on a card and shows on another.
pub trait Draws:
    converted::ColorDraws
    + Renderer<TextureId: Clone + Send + 'static, Error: Send + Sync + 'static>
    + ImportAll
    + ImportMem
{
}

impl<R> Draws for R
where
    R: converted::ColorDraws,
    R: Renderer<TextureId: Clone + Send + 'static, Error: Send + Sync + 'static>
        + ImportAll
        + ImportMem,
{
}

/// What also draws into the buffers of a card, which is what a monitor needs.
pub trait Shows: Draws + Bind<Dmabuf> {}

impl<R> Shows for R where R: Draws + Bind<Dmabuf> {}

/// A color of the profile as the renderer takes it, drawn as `how` says: on an HDR output it is
/// converted once here, as the surfaces that say nothing of their color are by the shader.
fn solid(how: Draw, Rgb(red, green, blue): Rgb) -> [f32; 4] {
    let part = |value: u8| f32::from(value) / 255.0;
    let color = [part(red), part(green), part(blue)];
    let [red, green, blue] = match how {
        Draw::Convert(conversion) => conversion.apply(color),
        Draw::AsIs => color,
    };
    [red, green, blue, 1.0]
}

pub enum Screen {
    Nested(Box<Nested>),
    Tty(Box<Cards>),
}

impl Screen {
    /// A window when there is a session to be in, the monitor when there is not.
    pub fn open(
        events: &LoopHandle<'static, App>,
        state: &mut State,
    ) -> Result<Self, Box<dyn Error>> {
        let hosted = ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
            .iter()
            .any(|name| env::var_os(name).is_some());
        Ok(if hosted {
            Self::Nested(Box::new(Nested::open(events, state)?))
        } else {
            Self::Tty(Box::new(Cards::open(events, state)?))
        })
    }

    pub fn redraw_if_needed(&mut self, state: &mut State) {
        match self {
            Self::Nested(screen) => screen.redraw_if_needed(state),
            Self::Tty(screen) => screen.redraw_if_needed(state),
        }
    }

    /// Answers the programs that handed over a buffer of the graphics card.
    pub fn take_buffers(&mut self, state: &mut State) {
        match self {
            Self::Nested(screen) => screen.take_buffers(state),
            Self::Tty(screen) => screen.take_buffers(state),
        }
    }

    /// What is wanted of the monitors changed. While nested they are the host's.
    pub fn set_up_again(&mut self, state: &mut State) {
        if let Self::Tty(screen) = self {
            screen.set_up_again(state);
        }
    }

    /// What is wanted of the color changed. While nested the screens are the host's.
    pub fn tint(&mut self, state: &State) {
        if let Self::Tty(screen) = self {
            screen.tint(state);
        }
    }

    pub fn timings(&self) -> &Timings {
        match self {
            Self::Nested(screen) => &screen.painter.timings,
            Self::Tty(screen) => screen.timings(),
        }
    }
}

/// What both screens draw with.
pub struct Painter {
    titles: Titles,
    /// One for each screen: what changed is told apart for each.
    solids: HashMap<u32, Solids>,
    timings: Timings,
}

impl Painter {
    fn new() -> Self {
        Self {
            titles: Titles::new(),
            solids: HashMap::new(),
            timings: Timings::default().measuring_gpu(env::var_os("SYSDECK_WM_TIMINGS").is_some()),
        }
    }

    fn elements<R: Draws>(
        &mut self,
        renderer: &mut R,
        state: &State,
        output: &Output,
    ) -> Result<Vec<Element<R>>, R::Error> {
        self.elements_for(renderer, state, output, Target::Screen)
    }

    /// What is drawn for `output`, for the screen itself or for a picture of it.
    fn elements_for<R: Draws>(
        &mut self,
        renderer: &mut R,
        state: &State,
        output: &Output,
        target: Target,
    ) -> Result<Vec<Element<R>>, R::Error> {
        // The titles of every screen, so that those of the others are not forgotten.
        let all: Vec<_> = state
            .space
            .outputs()
            .flat_map(|output| {
                let percent = percent_of(output);
                let titles = state.scene_of(output).titles;
                titles.into_iter().map(move |title| (title, percent))
            })
            .collect();
        let titles = self.titles.draw(&all, state);
        let screen = id_of(output).map_or(0, |id| id.0);
        let solids = self.solids.entry(screen).or_default();
        let scene = state.scene_of(output);
        compose(renderer, state, output, &scene, &titles, solids, target)
    }

    fn took(&mut self, since: Instant) {
        self.timings.add(since.elapsed());
    }
}

fn background(state: &State, output: &Output) -> [f32; 4] {
    background_for(state, output, Target::Screen)
}

fn background_for(state: &State, output: &Output, target: Target) -> [f32; 4] {
    let how = undescribed_on(&state.compat.color, output, target);
    backdrop(state.lock.is_locked(), state.colors.base, how)
}

/// What is behind everything: black while locked, the base color of the profile otherwise.
fn backdrop(locked: bool, base: Rgb, how: Draw) -> [f32; 4] {
    if locked { BLACK } else { solid(how, base) }
}

/// What a frame that was just drawn tells the programs about the buffers to make next.
type Scanout<'a> = (&'a SurfaceFeedback, &'a RenderElementStates);

/// Tells each program on the monitor which formats the planes take, so one shown as it is,
/// with no drawing, keeps being made in them and the others in those the card draws best. Says
/// how many times the window with the keyboard was told other formats than the last ones.
fn tell_buffers(state: &State, output: &Output, (feedback, states): Scanout) -> u64 {
    let changes = Cell::new(0_u64);
    for placed in state.scene_of(output).windows {
        let Some(window) = state.windows.get(&placed.window) else {
            continue;
        };
        window.with_surfaces(|surface, data| {
            update_surface_primary_scanout_output(
                surface,
                output,
                data,
                None,
                states,
                default_primary_scanout_output_compare,
            );
        });
        window.send_dmabuf_feedback(output, surface_primary_scanout_output, |surface, data| {
            let told = select_dmabuf_feedback(surface, states, &feedback.render, &feedback.scanout);
            if placed.focused && pace::feedback_switched(data, ptr::eq(told, &feedback.scanout)) {
                changes.set(changes.get().saturating_add(1));
            }
            told
        });
    }
    changes.get()
}

/// The clients that wait to draw their next frame are told they may.
fn ask_for_frames(state: &mut State, output: &Output, scanout: Option<Scanout>) {
    // What a mirror shows is drawn for the screen it mirrors, which asks for the frames: twice
    // would make programs draw at the pace of both.
    if state.mirror_source(output).is_some() {
        return;
    }
    if let Some(scanout) = scanout.filter(|_| !state.lock.is_locked()) {
        let changes = tell_buffers(state, output, scanout);
        state.pace.feedback_changed(changes);
    }
    // The clock of `presentation-time`, so a program can compare the two.
    let elapsed = Duration::from(Clock::<Monotonic>::new().now());
    let screen = id_of(output);
    // Windows behind the lock are not asked to draw.
    if !state.lock.is_locked() {
        for placed in state.scene_of(output).windows {
            if let Some(window) = state.windows.get(&placed.window) {
                window.with_surfaces(|_, states| tell_scale(states, output));
                window.send_frame(output, elapsed, None, |_, _| Some(output.clone()));
            }
            if placed.focused {
                state.pace.asked(Instant::now());
            }
        }
        state.send_layer_frames(output);
    }
    if let Some(surface) = screen.and_then(|id| state.lock.surface_on(id)) {
        with_surfaces_surface_tree(surface, |_, states| tell_scale(states, output));
        send_frames_surface_tree(surface, output, elapsed, None, |_, _| Some(output.clone()));
    }
    state.release_fifo(output);
    state.space.refresh();
    state.popups.cleanup();
}
