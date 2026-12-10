//! The screen while we are nested: a window of the host, drawn with OpenGL when something
//! changed and left alone when nothing did.

use std::error::Error;
use std::time::Instant;

use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::render_elements;
use smithay::backend::renderer::element::solid::{SolidColorBuffer, SolidColorRenderElement};
use smithay::backend::renderer::element::surface::WaylandSurfaceRenderElement;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use smithay::desktop::space::{SpaceRenderElements, space_render_elements};
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::calloop::LoopHandle;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};

use crate::app::App;
use crate::state::State;
use crate::tiling::{BORDER, tile};
use crate::titles::Titles;
use timings::Timings;

mod dmabuf;
mod syncobj;
mod timings;

const BACKGROUND: [f32; 4] = [0.12, 0.12, 0.18, 1.0];
const FRAME: [f32; 4] = [0.54, 0.71, 0.98, 1.0];

// Everything a frame is made of.
render_elements! {
    Element<=GlesRenderer>;
    Window=SpaceRenderElements<GlesRenderer, WaylandSurfaceRenderElement<GlesRenderer>>,
    Frame=SolidColorRenderElement,
    Title=MemoryRenderBufferRenderElement<GlesRenderer>,
}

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
        for window in state.space.elements() {
            window.send_frame(&self.output, elapsed, None, |_, _| {
                Some(self.output.clone())
            });
        }
        state.space.refresh();
        state.popups.cleanup();
    }

    fn render(&mut self, state: &State) -> Result<(), Box<dyn Error>> {
        let started = Instant::now();
        let scene = state.scene();
        let focused = scene.windows.iter().find(|window| window.focused);
        let frame = frame_around(focused.map(|window| tile(window.area)));
        let titles = self.titles.draw(&scene.titles, state);
        let whole = Rectangle::from_size(self.backend.window_size());
        {
            let (renderer, mut target) = self.backend.bind()?;
            // Front to back: windows and their menus, then what is drawn around them.
            let mut elements: Vec<Element> =
                space_render_elements(renderer, [&state.space], &self.output, 1.0)?
                    .into_iter()
                    .map(Element::from)
                    .collect();
            elements.extend(frame.iter().map(|(buffer, at)| {
                let at = at.to_physical(1);
                Element::from(SolidColorRenderElement::from_buffer(
                    buffer,
                    at,
                    1.0,
                    1.0,
                    Kind::Unspecified,
                ))
            }));
            for (picture, at) in &titles {
                let element = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    at.to_f64().to_physical(1.0),
                    picture,
                    None,
                    None,
                    None,
                    Kind::Unspecified,
                )?;
                elements.push(element.into());
            }
            self.damage
                .render_output(renderer, &mut target, 0, &elements, BACKGROUND)?;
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

/// The four sides of the frame of the focused window.
fn frame_around(
    tile: Option<Rectangle<i32, Logical>>,
) -> Vec<(SolidColorBuffer, Point<i32, Logical>)> {
    let Some(tile) = tile else {
        return Vec::new();
    };
    let (x, y) = (tile.loc.x, tile.loc.y);
    let (width, height) = (tile.size.w, tile.size.h);
    let right = x.saturating_add(width).saturating_sub(BORDER);
    let bottom = y.saturating_add(height).saturating_sub(BORDER);
    [
        ((x, y), (width, BORDER)),
        ((x, bottom), (width, BORDER)),
        ((x, y), (BORDER, height)),
        ((right, y), (BORDER, height)),
    ]
    .into_iter()
    .map(|(at, size)| (SolidColorBuffer::new(size, FRAME), at.into()))
    .collect()
}
