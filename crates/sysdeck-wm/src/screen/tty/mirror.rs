//! A screen that mirrors another shows its picture scaled to fit and centered, with bars where
//! the shapes differ (`crate::fitting`).

use smithay::backend::renderer::element::render_elements;
use smithay::backend::renderer::element::utils::{
    Relocate, RelocateRenderElement, RescaleRenderElement,
};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::utils::{Physical, Point};

use super::super::elements::Element;

render_elements! {
    /// What one monitor draws: its own picture, or the one of the screen it mirrors, scaled.
    /// The output manager takes a single kind of element for all the monitors.
    pub Shown<=GlesRenderer>;
    Plain=Element,
    Mirrored=Fitted,
}

/// The elements of a picture drawn for one screen, to be drawn on another.
pub type Fitted = RelocateRenderElement<RescaleRenderElement<Element>>;

/// Scales and moves each element: the corner of the picture is where it was, then centered.
pub fn fitted(elements: Vec<Element>, scale: f64, offset: (i32, i32)) -> Vec<Fitted> {
    let corner = Point::<i32, Physical>::from((0, 0));
    elements
        .into_iter()
        .map(|element| {
            let scaled = RescaleRenderElement::from_element(element, corner, scale);
            RelocateRenderElement::from_element(scaled, offset, Relocate::Relative)
        })
        .collect()
}
