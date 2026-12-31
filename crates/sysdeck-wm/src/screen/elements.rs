//! What a frame is made of, from the front to the back: menus, each floating window with its
//! title and frame, the tiled windows, and what is drawn around them.

use sysdeck_compositor::backend::renderer::element::Kind;
use sysdeck_compositor::backend::renderer::element::memory::MemoryRenderBuffer;
use sysdeck_compositor::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use sysdeck_compositor::backend::renderer::element::render_elements;
use sysdeck_compositor::backend::renderer::element::solid::SolidColorRenderElement;
use sysdeck_compositor::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use sysdeck_compositor::backend::renderer::{ImportAll, ImportMem};
use sysdeck_compositor::desktop::{PopupManager, Window};
use sysdeck_compositor::output::Output;
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::utils::{Logical, Physical, Point, Rectangle, Scale};
use sysdeck_look::{Colors, Rgb};
use sysdeck_wm_tree::{Placement, Scene, Title};

use super::candidate::kind_of;
use super::converted::{ColorDraws, Drawn, Picture, drawn};
use super::fitted::{self, Fitted};
use super::solids::Solids;
use super::{Draws, solid};
use crate::color_management::{Target, draw_on, undescribed_on};
use crate::color_policy::Draw;
use crate::fitting::Fit;
use crate::monitors::id_of;
use crate::state::State;
use crate::tiling::{BORDER, tile};
use crate::veil;

render_elements! {
    pub Element<R> where R: ImportAll + ImportMem + ColorDraws;
    Surface=Drawn<R>,
    Fitted=Fitted<R>,
    Frame=SolidColorRenderElement,
    Title=Picture<R>,
}

/// A surface drawn as it is: its colors are not looked at.
impl<R: ImportAll + ImportMem + ColorDraws> From<WaylandSurfaceRenderElement<R>> for Element<R> {
    fn from(element: WaylandSurfaceRenderElement<R>) -> Self {
        Self::Surface(element.into())
    }
}

/// The frame of one screen. Places are those of all the screens together; `Frame` counts them
/// from the corner of this one.
pub fn compose<R: Draws>(
    renderer: &mut R,
    state: &State,
    output: &Output,
    scene: &Scene,
    titles: &[(Title, MemoryRenderBuffer)],
    solids: &mut Solids,
    target: Target,
) -> Result<Vec<Element<R>>, R::Error> {
    solids.restart();
    let corner = state.space.output_geometry(output).map(|area| area.loc);
    let mut frame = Frame {
        renderer,
        state,
        output,
        corner: corner.unwrap_or_default(),
        scale: output.current_scale().fractional_scale().into(),
        titles,
        solids,
        undescribed: undescribed_on(&state.compat.color, output, target),
        target,
        elements: Vec::new(),
    };
    if state.lock.is_locked() {
        // Nothing of the windows, not even behind the surface of the locker.
        if let Some(surface) = id_of(output).and_then(|id| state.lock.surface_on(id)) {
            frame.surfaces(surface, frame.corner, Kind::Unspecified);
        }
        frame.veil(output);
        return Ok(frame.elements);
    }
    for placed in scene.windows.iter().rev() {
        if let Some(window) = state.windows.get(&placed.window) {
            frame.menus(window, state.fit_of(placed));
        }
    }
    for (surface, at) in state.layer_surfaces(output) {
        frame.surfaces(&surface, at, Kind::Unspecified);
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

struct Frame<'a, R: Draws> {
    renderer: &'a mut R,
    state: &'a State,
    output: &'a Output,
    corner: Point<i32, Logical>,
    scale: Scale<f64>,
    titles: &'a [(Title, MemoryRenderBuffer)],
    solids: &'a mut Solids,
    /// What it is drawn for: the screen, or a picture of it.
    target: Target,
    /// How what says nothing of its color is drawn on this screen: the solids and the titles.
    undescribed: Draw,
    elements: Vec<Element<R>>,
}

// Places on the screen, in pixels: these sums cannot overflow.
#[allow(clippy::arithmetic_side_effects)]
impl<R: Draws> Frame<'_, R> {
    fn menus(&mut self, window: &Window, fit: Option<Fit>) {
        let (Some(at), Some(top)) = (self.state.space.element_location(window), window.toplevel())
        else {
            return;
        };
        for (popup, offset) in PopupManager::popups_for_surface(top.wl_surface()) {
            let at = at + offset - popup.geometry().loc;
            self.surfaces_fitted(popup.wl_surface(), at, fit, Kind::Unspecified);
        }
    }

    fn window(&mut self, placed: &Placement) {
        let Some(window) = self.state.windows.get(&placed.window) else {
            return;
        };
        let at = self.state.space.element_location(window);
        if let (Some(at), Some(top)) = (at, window.toplevel()) {
            let (fit, kind) = (self.state.fit_of(placed), kind_of(placed));
            self.surfaces_fitted(top.wl_surface(), at - window.geometry().loc, fit, kind);
        }
    }

    /// A surface where it is, of `kind`, or scaled and centered on its area if it is shown at `fit`
    /// (then it is always drawn: it is not the size of the screen).
    fn surfaces_fitted(
        &mut self,
        surface: &WlSurface,
        at: Point<i32, Logical>,
        fit: Option<Fit>,
        kind: Kind,
    ) {
        let Some(fit) = fit else {
            return self.surfaces(surface, at, kind);
        };
        let (at, origin) = (self.pixels(at), self.pixels(fit.corner.to_i32_round()));
        let how = draw_on(&self.state.compat.color, surface, self.output, self.target);
        let scaled = fitted::surfaces(self.renderer, how, surface, at, self.scale, &fit, origin);
        self.elements.extend(scaled.into_iter().map(Element::from));
    }

    fn floating(&mut self, placed: &Placement) -> Result<(), R::Error> {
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
        self.solid(tile(area), solid(self.undescribed, around));
        Ok(())
    }

    fn surfaces(&mut self, surface: &WlSurface, at: Point<i32, Logical>, kind: Kind) {
        let at = self.pixels(at);
        let tree = render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(
            self.renderer,
            surface,
            at,
            self.scale,
            1.0,
            kind,
        );
        let how = draw_on(&self.state.compat.color, surface, self.output, self.target);
        let tree = drawn::<_, _, Drawn<R>>(self.renderer, how, tree);
        self.elements.extend(tree.into_iter().map(Element::from));
    }

    /// A place of all the screens together, in pixels of this one.
    fn pixels(&self, at: Point<i32, Logical>) -> Point<i32, Physical> {
        (at - self.corner)
            .to_f64()
            .to_physical(self.scale)
            .to_i32_round()
    }

    fn title(&mut self, title: &Title, picture: &MemoryRenderBuffer) -> Result<(), R::Error> {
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
        let shown = drawn::<_, _, Picture<R>>(self.renderer, self.undescribed, vec![element]);
        self.elements.extend(shown.into_iter().map(Element::from));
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
            let color = solid(self.undescribed, border.color(self.state.colors));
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
        self.elements.extend(element.map(Element::<R>::from));
    }
}

#[cfg(test)]
mod tests;
