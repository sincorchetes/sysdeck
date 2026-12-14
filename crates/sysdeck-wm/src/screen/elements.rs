//! What a frame is made of, from the front to the back: menus, each floating window with its
//! title and frame, the tiled windows, and what is drawn around them.

use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::render_elements;
use smithay::backend::renderer::element::solid::SolidColorRenderElement;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::gles::{GlesError, GlesRenderer};
use smithay::desktop::{PopupManager, Window};
use smithay::output::Output;
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale};
use sysdeck_look::{Colors, Rgb};
use sysdeck_wm_tree::{Placement, Scene, Title};

use super::solid;
use super::solids::Solids;
use crate::monitors::id_of;
use crate::state::State;
use crate::tiling::{BORDER, tile};
use crate::veil;

render_elements! {
    pub Element<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Frame=SolidColorRenderElement,
    Title=MemoryRenderBufferRenderElement<GlesRenderer>,
}

/// The frame of one screen. Places are those of all the screens together; `Frame` counts them
/// from the corner of this one.
pub fn compose(
    renderer: &mut GlesRenderer,
    state: &State,
    output: &Output,
    scene: &Scene,
    titles: &[(Title, MemoryRenderBuffer)],
    solids: &mut Solids,
) -> Result<Vec<Element>, GlesError> {
    solids.restart();
    let corner = state.space.output_geometry(output).map(|area| area.loc);
    let mut frame = Frame {
        renderer,
        state,
        corner: corner.unwrap_or_default(),
        scale: output.current_scale().fractional_scale().into(),
        titles,
        solids,
        elements: Vec::new(),
    };
    if state.lock.is_locked() {
        // Nothing of the windows, not even behind the surface of the locker.
        if let Some(surface) = id_of(output).and_then(|id| state.lock.surface_on(id)) {
            frame.surfaces(surface, frame.corner);
        }
        frame.veil(output);
        return Ok(frame.elements);
    }
    for placed in scene.windows.iter().rev() {
        if let Some(window) = state.windows.get(&placed.window) {
            frame.menus(window);
        }
    }
    for (surface, at) in state.layer_surfaces(output) {
        frame.surfaces(&surface, at);
    }
    for placed in scene.windows.iter().rev().filter(|p| p.floating) {
        frame.floating(placed)?;
    }
    for placed in scene.windows.iter().filter(|p| !p.floating) {
        frame.window(placed);
        if !placed.fullscreen {
            frame.frame_around(tile(placed.area), border(frame.state, placed));
        }
    }
    let here = |title: &Title| scene.titles.iter().any(|t| t.window == title.window);
    for (title, picture) in titles.iter().filter(|(t, _)| !t.floating && here(t)) {
        frame.title(title, picture)?;
    }
    frame.veil(output);
    Ok(frame.elements)
}

/// What tells the border of a window: its program rang the bell, the keys resize it, it has
/// the keyboard, or neither.
#[derive(Clone, Copy)]
enum Border {
    Ringing,
    Resizing,
    Focused,
    Quiet,
}

impl Border {
    fn color(self, colors: Colors) -> Rgb {
        match self {
            Self::Ringing => colors.warn,
            Self::Resizing => colors.good,
            Self::Focused => colors.accent,
            Self::Quiet => colors.muted,
        }
    }
}

fn border(state: &State, placed: &Placement) -> Border {
    if state.bell.is_ringing(placed.window) {
        Border::Ringing
    } else if placed.focused && !placed.floating && state.tile_resize.mode {
        Border::Resizing
    } else if placed.focused {
        Border::Focused
    } else {
        Border::Quiet
    }
}

struct Frame<'a> {
    renderer: &'a mut GlesRenderer,
    state: &'a State,
    corner: Point<i32, Logical>,
    scale: Scale<f64>,
    titles: &'a [(Title, MemoryRenderBuffer)],
    solids: &'a mut Solids,
    elements: Vec<Element>,
}

// Places on the screen, in pixels: these sums cannot overflow.
#[allow(clippy::arithmetic_side_effects)]
impl Frame<'_> {
    fn menus(&mut self, window: &Window) {
        let (Some(at), Some(top)) = (self.state.space.element_location(window), window.toplevel())
        else {
            return;
        };
        for (popup, offset) in PopupManager::popups_for_surface(top.wl_surface()) {
            let at = at + offset - popup.geometry().loc;
            self.surfaces(popup.wl_surface(), at);
        }
    }

    fn window(&mut self, placed: &Placement) {
        let Some(window) = self.state.windows.get(&placed.window) else {
            return;
        };
        let at = self.state.space.element_location(window);
        if let (Some(at), Some(top)) = (at, window.toplevel()) {
            self.surfaces(top.wl_surface(), at - window.geometry().loc);
        }
    }

    fn floating(&mut self, placed: &Placement) -> Result<(), GlesError> {
        let Some(area) = self.state.desktop.floating_area(placed.window) else {
            return Ok(());
        };
        self.window(placed);
        let titles = self.titles;
        for (title, picture) in titles {
            if title.floating && title.window == placed.window {
                self.title(title, picture)?;
            }
        }
        // The frame, so that what is under it does not show through.
        let colors = self.state.colors;
        let around = border(self.state, placed).color(colors);
        self.solid(tile(area), solid(around));
        Ok(())
    }

    fn surfaces(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
        at: Point<i32, Logical>,
    ) {
        let at = self.pixels(at);
        self.elements
            .extend(render_elements_from_surface_tree::<_, Element>(
                self.renderer,
                surface,
                at,
                self.scale,
                1.0,
                Kind::Unspecified,
            ));
    }

    /// A place of all the screens together, in pixels of this one.
    fn pixels(&self, at: Point<i32, Logical>) -> Point<i32, Physical> {
        (at - self.corner)
            .to_f64()
            .to_physical(self.scale)
            .to_i32_round()
    }

    fn title(&mut self, title: &Title, picture: &MemoryRenderBuffer) -> Result<(), GlesError> {
        let at: Point<i32, Logical> = (title.area.x, title.area.y).into();
        let size = tile(title.area).size;
        // All of the picture, which has the pixels of the screen. Left unsaid it would be
        // only the part of it as large as the room it takes.
        let picture_size = size.to_f64().to_physical(self.scale);
        let whole = Rectangle::from_size((picture_size.w, picture_size.h).into());
        let element = MemoryRenderBufferRenderElement::from_buffer(
            self.renderer,
            self.pixels(at).to_f64(),
            picture,
            None,
            Some(whole),
            Some(size),
            Kind::Unspecified,
        )?;
        self.elements.push(element.into());
        Ok(())
    }

    /// The four sides of the frame of a tiled window: the accent where the keyboard is.
    fn frame_around(&mut self, area: Rectangle<i32, Logical>, border: Border) {
        let (x, y) = (area.loc.x, area.loc.y);
        let (width, height) = (area.size.w, area.size.h);
        let right = x.saturating_add(width).saturating_sub(BORDER);
        let bottom = y.saturating_add(height).saturating_sub(BORDER);
        for (at, size) in [
            ((x, y), (width, BORDER)),
            ((x, bottom), (width, BORDER)),
            ((x, y), (BORDER, height)),
            ((right, y), (BORDER, height)),
        ] {
            let color = solid(border.color(self.state.colors));
            self.solid(Rectangle::new(at.into(), size.into()), color);
        }
    }

    /// Darker over all of this screen, in front of everything, if it is under the veil.
    fn veil(&mut self, output: &Output) {
        if !self.state.veil.covers(&output.name()) {
            return;
        }
        let Some(area) = self.state.space.output_geometry(output) else {
            return;
        };
        let whole = Rectangle::new((0, 0).into(), area.size);
        let element = self.solids.next(whole, self.scale, veil::COLOR);
        if let Some(element) = element {
            self.elements.insert(0, element.into());
        }
    }

    fn solid(&mut self, mut area: Rectangle<i32, Logical>, color: [f32; 4]) {
        area.loc -= self.corner;
        let element = self.solids.next(area, self.scale, color);
        self.elements.extend(element.map(Element::from));
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_look::MOCHA;

    use super::*;

    #[test]
    fn each_state_of_a_border_has_a_color_of_its_own() {
        let colors = [
            Border::Ringing.color(MOCHA),
            Border::Resizing.color(MOCHA),
            Border::Focused.color(MOCHA),
            Border::Quiet.color(MOCHA),
        ];
        assert_eq!(colors, [MOCHA.warn, MOCHA.good, MOCHA.accent, MOCHA.muted]);
    }
}
