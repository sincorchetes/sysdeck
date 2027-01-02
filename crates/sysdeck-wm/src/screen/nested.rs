//! The screen while we are nested: a window of the host.

use std::error::Error;
use std::time::Instant;

use sysdeck_compositor::backend::renderer::damage::OutputDamageTracker;
use sysdeck_compositor::backend::renderer::gles::GlesRenderer;
use sysdeck_compositor::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use sysdeck_compositor::output::{Mode, Output, PhysicalProperties, Subpixel};
use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::utils::{Physical, Rectangle, Size, Transform};

use super::{Painter, Screen, ask_for_frames, background, capture, dmabuf, syncobj};
use crate::app::App;
use crate::state::State;

pub struct Nested {
    backend: WinitGraphicsBackend<GlesRenderer>,
    output: Output,
    damage: OutputDamageTracker,
    pub(super) painter: Painter,
}

impl Nested {
    pub fn open(events: &LoopHandle<'_, App>, state: &mut State) -> Result<Self, Box<dyn Error>> {
        let (mut backend, host) = winit::init::<GlesRenderer>()?;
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
        state.add_screen(&output);
        let damage = OutputDamageTracker::from_output(&output);

        events.insert_source(host, |event, _, app| {
            let Screen::Nested(screen) = &mut app.screen else {
                return;
            };
            match event {
                WinitEvent::Resized { size, .. } => {
                    set_size(&screen.output, size);
                    app.state.screens_changed();
                }
                WinitEvent::Input(event) => app.state.input(event),
                WinitEvent::Redraw => screen.draw(&mut app.state),
                WinitEvent::CloseRequested => app.state.stop.stop(),
                WinitEvent::Focus(_) => {}
            }
        })?;

        dmabuf::offer(backend.renderer(), state);
        syncobj::offer(backend.renderer(), state);
        state.capture.offer(backend.renderer(), None);
        Ok(Self {
            backend,
            output,
            damage,
            painter: Painter::new(),
        })
    }

    pub fn redraw_if_needed(&mut self, state: &mut State) {
        if state.needs_redraw {
            state.needs_redraw = false;
            self.backend.window().request_redraw();
        }
    }

    pub fn take_buffers(&mut self, state: &mut State) {
        dmabuf::take_buffers(self.backend.renderer(), state);
        capture::if_asked(self.backend.renderer(), &mut self.painter, state);
        capture::serve(self.backend.renderer(), &mut self.painter, None, state);
    }

    fn draw(&mut self, state: &mut State) {
        if let Err(error) = self.render(state) {
            eprintln!("sysdeck-wm: could not draw: {error}");
            return;
        }
        state.locked_frame_shown(&self.output);
        state.screen_drawn(&self.output);
        ask_for_frames(state, &self.output, None);
    }

    fn render(&mut self, state: &State) -> Result<(), Box<dyn Error>> {
        let started = Instant::now();
        let whole = Rectangle::from_size(self.backend.window_size());
        {
            let (renderer, mut target) = self.backend.bind()?;
            let elements = self.painter.elements(renderer, state, &self.output)?;
            self.damage.render_output(
                renderer,
                &mut target,
                0,
                &elements,
                background(state, &self.output),
            )?;
        }
        // Handing the frame over may wait for the host, so it is not counted.
        self.painter.took(started);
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
