#![allow(clippy::unwrap_used)]

use std::cell::RefCell;

use sysdeck_compositor::backend::renderer::colorspace::ColorSpace;
use sysdeck_compositor::backend::renderer::test::{DummyError, DummyFrame, DummyRenderer};

use super::*;

thread_local! {
    static NO_SHADER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn note(event: impl Into<String>) {
    EVENTS.with(|events| events.borrow_mut().push(event.into()));
}

fn events() -> Vec<String> {
    EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()))
}

impl ColorDraws for DummyRenderer {
    fn program(&mut self) -> Option<Shader> {
        (!NO_SHADER.get()).then(|| Shader::new("shader"))
    }

    fn override_program(_: &mut DummyFrame, shader: &Shader, uniforms: Vec<Uniform<'static>>) {
        let name = shader.is::<&str>().unwrap();
        note(format!("on {name} with {} uniforms", uniforms.len()));
    }

    fn clear_program(_: &mut DummyFrame) {
        note("off");
    }
}

/// An element that draws by saying so, and fails if it was made to.
struct Probe {
    id: Id,
    fails: bool,
}

impl Probe {
    fn new(fails: bool) -> Self {
        Self {
            id: Id::new(),
            fails,
        }
    }
}

fn area() -> Rectangle<i32, Physical> {
    Rectangle::new((3, 4).into(), (5, 6).into())
}

impl Element for Probe {
    fn id(&self) -> &Id {
        &self.id
    }
    fn current_commit(&self) -> CommitCounter {
        CommitCounter::from(7)
    }
    fn src(&self) -> Rectangle<f64, Buffer> {
        Rectangle::from_size((5.0, 6.0).into())
    }
    fn geometry(&self, _: Scale<f64>) -> Rectangle<i32, Physical> {
        area()
    }
    fn damage_since(&self, _: Scale<f64>, _: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        DamageSet::from_slice(&[area()])
    }
    fn opaque_regions(&self, _: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        OpaqueRegions::from_slice(&[area()])
    }
    fn transform(&self) -> Transform {
        Transform::Flipped90
    }
    fn alpha(&self) -> f32 {
        0.5
    }
    fn kind(&self) -> Kind {
        Kind::Cursor
    }
}

impl RenderElement<DummyRenderer> for Probe {
    fn draw(
        &self,
        _: &mut DummyFrame,
        _: Rectangle<f64, Buffer>,
        _: Rectangle<i32, Physical>,
        _: &[Rectangle<i32, Physical>],
        _: &[Rectangle<i32, Physical>],
        _: Option<&UserDataMap>,
    ) -> Result<(), DummyError> {
        note("draw");
        if self.fails {
            Err(DummyError::SyncInterrupted)
        } else {
            Ok(())
        }
    }
}

fn converted(fails: bool) -> Converted<DummyRenderer, Probe> {
    let conversion = Conversion::new(ColorSpace::SRGB, ColorSpace::HDR10, 203.0).unwrap();
    Converted::new(Probe::new(fails), Shader::new("shader"), conversion)
}

fn draw(element: &Converted<DummyRenderer, Probe>) -> Result<(), DummyError> {
    let src = Rectangle::from_size((5.0, 6.0).into());
    element.draw(&mut DummyFrame, src, area(), &[], &[], None)
}

#[test]
fn the_shader_is_on_only_while_the_element_draws() {
    events();
    draw(&converted(false)).unwrap();
    assert_eq!(events(), ["on shader with 5 uniforms", "draw", "off"]);
}

#[test]
fn the_shader_is_taken_off_when_the_draw_fails_and_the_error_goes_on() {
    events();
    let result = draw(&converted(true));
    assert!(matches!(result, Err(DummyError::SyncInterrupted)));
    assert_eq!(events(), ["on shader with 5 uniforms", "draw", "off"]);
}

#[test]
fn it_is_where_and_as_large_as_the_element_it_wraps() {
    let element = converted(false);
    let scale = Scale::from(1.0);
    assert_eq!(element.geometry(scale), area());
    assert_eq!(element.alpha(), 0.5);
    assert_eq!(element.id(), element.inner.id());
    assert!(matches!(element.kind(), Kind::Cursor));
    assert_eq!(element.src(), element.inner.src());
    assert_eq!(element.transform(), Transform::Flipped90);
    assert_eq!(element.location(scale), area().loc);
    assert_eq!(element.current_commit(), CommitCounter::from(7));
    assert_eq!(element.damage_since(scale, None).len(), 1);
    assert_eq!(element.opaque_regions(scale).len(), 1);
}

#[test]
fn it_is_never_put_on_a_plane() {
    let mut renderer = DummyRenderer;
    assert!(converted(false).underlying_storage(&mut renderer).is_none());
}

#[derive(Debug, PartialEq)]
enum Out {
    Plain(&'static str),
    Converted,
}

impl From<&'static str> for Out {
    fn from(name: &'static str) -> Self {
        Self::Plain(name)
    }
}

impl From<Converted<DummyRenderer, &'static str>> for Out {
    fn from(_: Converted<DummyRenderer, &'static str>) -> Self {
        Self::Converted
    }
}

fn conversion() -> Conversion {
    Conversion::new(ColorSpace::SRGB, ColorSpace::HDR10, 203.0).unwrap()
}

#[test]
fn what_is_drawn_as_it_is_stays_as_it_is() {
    let out: Vec<Out> = drawn(&mut DummyRenderer, Draw::AsIs, vec!["a", "b"]);
    assert_eq!(out, [Out::Plain("a"), Out::Plain("b")]);
}

#[test]
fn what_is_to_be_converted_is_converted_one_by_one() {
    let out: Vec<Out> = drawn(
        &mut DummyRenderer,
        Draw::Convert(conversion()),
        vec!["a", "b"],
    );
    assert_eq!(out, [Out::Converted, Out::Converted]);
}

#[test]
fn a_renderer_with_no_shader_draws_what_was_to_be_converted_as_it_is() {
    NO_SHADER.set(true);
    let out: Vec<Out> = drawn(&mut DummyRenderer, Draw::Convert(conversion()), vec!["a"]);
    assert_eq!(out, [Out::Plain("a")]);
}
