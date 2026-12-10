//! The screen while we are nested: a window of the host, drawn with OpenGL when something
//! changed and left alone when nothing did.

use std::error::Error;
use std::time::Instant;

use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use smithay::desktop::utils::send_frames_surface_tree;
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::calloop::LoopHandle;
use smithay::utils::{Physical, Rectangle, Size, Transform};

use crate::app::App;
use crate::state::State;
use crate::titles::Titles;
use elements::compose;
use timings::Timings;

mod dmabuf;
mod elements;
mod syncobj;
mod timings;

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const BACKGROUND: [f32; 4] = [0.12, 0.12, 0.18, 1.0];
pub struct Screen {
    backend: WinitGraphicsBackend<GlesRenderer>,
    output: Output,
    damage: OutputDamageTracker,
    titles: Titles,
    pub timings: Timings,
}

impl Screen {
    pub fn open(events: &LoopHandle<'_, App>, state: &mut State) -> Result<Self, Box<dyn Error>> {
        let (backend, host) = winit::init::<GlesRenderer>()?;
        let output = Output::new(
            "nested-1".to_string(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "sysdeck".into(),
                model: "nested".into(),
                serial_number: String::new(),
            },
        );
        // The global lives as long as the compositor.
        output.create_global::<State>(&state.display);
        set_size(&output, backend.window_size());
        state.space.map_output(&output, (0, 0));
        let damage = OutputDamageTracker::from_output(&output);

        events.insert_source(host, |event, _, app| match event {
            WinitEvent::Resized { size, .. } => {
                set_size(&app.screen.output, size);
                app.state.arrange();
                app.state.size_lock_surface();
            }
            WinitEvent::Input(event) => app.state.input(event),
            WinitEvent::Redraw => app.screen.draw(&mut app.state),
            WinitEvent::CloseRequested => app.state.stop.stop(),
            WinitEvent::Focus(_) => {}
        })?;

        let mut screen = Self {
            backend,
            output,
            damage,
            titles: Titles::new(),
            timings: Timings::default(),
        };
        screen.offer_dmabuf(state);
        screen.offer_syncobj(state);
        Ok(screen)
    }

    pub fn redraw_if_needed(&mut self, state: &mut State) {
        if state.needs_redraw {
            state.needs_redraw = false;
            self.backend.window().request_redraw();
        }
    }

    fn draw(&mut self, state: &mut State) {
        if let Err(error) = self.render(state) {
            eprintln!("sysdeck-wm: could not draw: {error}");
            return;
        }
        // The clients that wait to draw their next frame are told they may.
        let elapsed = state.started.elapsed();
        // Windows behind the lock are not asked to draw.
        let seen = state.space.elements().filter(|_| !state.lock.is_locked());
        for window in seen {
            window.send_frame(&self.output, elapsed, None, |_, _| {
                Some(self.output.clone())
            });
        }
        state.lock.shown();
        if let Some(surface) = state.lock.surface() {
            send_frames_surface_tree(surface, &self.output, elapsed, None, |_, _| {
                Some(self.output.clone())
            });
        }
        state.space.refresh();
        state.popups.cleanup();
    }

    fn render(&mut self, state: &State) -> Result<(), Box<dyn Error>> {
        let started = Instant::now();
        let scene = state.scene();
        let titles = self.titles.draw(&scene.titles, state);
        let whole = Rectangle::from_size(self.backend.window_size());
        {
            let (renderer, mut target) = self.backend.bind()?;
            let elements = compose(renderer, state, &scene, &titles)?;
            let background = if state.lock.is_locked() {
                BLACK
            } else {
                BACKGROUND
            };
            self.damage
                .render_output(renderer, &mut target, 0, &elements, background)?;
        }
        // Handing the frame over may wait for the host, so it is not counted.
        self.timings.add(started.elapsed());
        self.backend.submit(Some(&[whole]))?;
        Ok(())
    }
}

fn set_size(output: &Output, size: Size<i32, Physical>) {
    let mode = Mode {
        size,
        refresh: 60_000,
    };
    output.change_current_state(
        Some(mode),
        Some(Transform::Flipped180),
        None,
        Some((0, 0).into()),
    );
    output.set_preferred(mode);
}
