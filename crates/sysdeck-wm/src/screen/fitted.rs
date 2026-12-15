//! A fullscreen window that is not the size of its screen, drawn scaled and centered
//! (`crate::fitting`); `crate::hit` tells the pointer the same.

use smithay::backend::renderer::element::Kind;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::utils::{
    Relocate, RelocateRenderElement, RescaleRenderElement,
};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Physical, Point, Scale};

use crate::fitting::Fit;

pub type Fitted =
    RelocateRenderElement<RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>>;

/// The surface tree drawn where it would be, `at` on this screen, then scaled about `origin`, the
/// place of the corner of the area on this screen, and moved to be centered.
// Places on the screen, in pixels: these sums cannot overflow.
#[allow(clippy::arithmetic_side_effects)]
pub fn surfaces(
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    at: Point<i32, Physical>,
    scale: Scale<f64>,
    fit: &Fit,
    origin: Point<i32, Physical>,
) -> Vec<Fitted> {
    let centered = (fit.shown - fit.corner).to_physical(scale).to_i32_round();
    render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
        renderer,
        surface,
        at,
        scale,
        1.0,
        Kind::Unspecified,
    )
    .into_iter()
    .map(|element| {
        let scaled = RescaleRenderElement::from_element(element, origin, fit.scale);
        RelocateRenderElement::from_element(scaled, centered, Relocate::Relative)
    })
    .collect()
}
