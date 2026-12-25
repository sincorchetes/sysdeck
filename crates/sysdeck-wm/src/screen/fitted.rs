//! A fullscreen window that is not the size of its screen, drawn scaled and centered
//! (`crate::fitting`); `crate::hit` tells the pointer the same.

use sysdeck_compositor::backend::renderer::element::Kind;
use sysdeck_compositor::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use sysdeck_compositor::backend::renderer::element::utils::{
    Relocate, RelocateRenderElement, RescaleRenderElement,
};
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::utils::{Physical, Point, Scale};

use super::Draws;
use super::converted::{Drawn, drawn};
use crate::color_policy::Draw;
use crate::fitting::Fit;

pub type Fitted<R> = RelocateRenderElement<RescaleRenderElement<Drawn<R>>>;

/// The surface tree drawn where it would be, `at` on this screen, then scaled about `origin`, the
/// place of the corner of the area on this screen, and moved to be centered. `how` is how its
/// colors are drawn.
// Places on the screen, in pixels: these sums cannot overflow.
#[allow(clippy::arithmetic_side_effects)]
pub fn surfaces<R: Draws>(
    renderer: &mut R,
    how: Draw,
    surface: &WlSurface,
    at: Point<i32, Physical>,
    scale: Scale<f64>,
    fit: &Fit,
    origin: Point<i32, Physical>,
) -> Vec<Fitted<R>> {
    let centered = (fit.shown - fit.corner).to_physical(scale).to_i32_round();
    let tree = render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(
        renderer,
        surface,
        at,
        scale,
        1.0,
        Kind::Unspecified,
    );
    drawn(renderer, how, tree)
        .into_iter()
        .map(|element| {
            let scaled = RescaleRenderElement::from_element(element, origin, fit.scale);
            RelocateRenderElement::from_element(scaled, centered, Relocate::Relative)
        })
        .collect()
}
