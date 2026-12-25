//! A screen that mirrors another shows its picture scaled to fit and centered, with bars where
//! the shapes differ (`crate::fitting`).

use sysdeck_compositor::backend::renderer::element::render_elements;
use sysdeck_compositor::backend::renderer::element::utils::{
    Relocate, RelocateRenderElement, RescaleRenderElement,
};
use sysdeck_compositor::backend::renderer::{ImportAll, ImportMem};
use sysdeck_compositor::utils::{Physical, Point};

use super::super::Draws;
use super::super::converted::ColorDraws;
use super::super::elements::Element;

render_elements! {
    /// What one monitor draws: its own picture, or the one of the screen it mirrors, scaled.
    /// The output manager takes a single kind of element for all the monitors.
    pub Shown<R> where R: ImportAll + ImportMem + ColorDraws;
    Plain=Element<R>,
    Mirrored=Fitted<R>,
}

/// The elements of a picture drawn for one screen, to be drawn on another.
pub type Fitted<R> = RelocateRenderElement<RescaleRenderElement<Element<R>>>;

/// Scales and moves each element: the corner of the picture is where it was, then centered.
pub fn fitted<R: Draws>(
    elements: Vec<Element<R>>,
    scale: f64,
    offset: (i32, i32),
) -> Vec<Fitted<R>> {
    let corner = Point::<i32, Physical>::from((0, 0));
    elements
        .into_iter()
        .map(|element| {
            let scaled = RescaleRenderElement::from_element(element, corner, scale);
            RelocateRenderElement::from_element(scaled, offset, Relocate::Relative)
        })
        .collect()
}
