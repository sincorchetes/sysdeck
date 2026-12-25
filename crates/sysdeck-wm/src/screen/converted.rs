//! A surface whose colors are converted on the way to the screen (`docs/design/color.md`, "HDR in the
//! renderer"): drawn by composition with the shader of the fork, never put on a plane.

use std::any::Any;
use std::rc::Rc;

use sysdeck_compositor::backend::drm::DrmDeviceFd;
use sysdeck_compositor::backend::renderer::colorspace::Conversion;
use sysdeck_compositor::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use sysdeck_compositor::backend::renderer::element::surface::WaylandSurfaceRenderElement;
use sysdeck_compositor::backend::renderer::element::{
    Element, Id, Kind, RenderElement, render_elements,
};
use sysdeck_compositor::backend::renderer::gles::{
    GlesFrame, GlesRenderer, GlesTexProgram, Uniform, color_transform_uniforms,
};
use sysdeck_compositor::backend::renderer::multigpu::MultiRenderer;
use sysdeck_compositor::backend::renderer::multigpu::gbm::GbmGlesBackend;
use sysdeck_compositor::backend::renderer::utils::{CommitCounter, DamageSet, OpaqueRegions};
use sysdeck_compositor::backend::renderer::{ImportAll, ImportMem, Renderer, Texture};
use sysdeck_compositor::utils::user_data::UserDataMap;
use sysdeck_compositor::utils::{Buffer, Physical, Point, Rectangle, Scale, Transform};

use crate::color_policy::Draw;

/// The shader of color of a renderer, as that renderer made it. What it is depends on the renderer, which
/// is the only one that looks inside (`ColorDraws::override_program`); the elements only carry it.
#[derive(Clone)]
pub struct Shader(Rc<dyn Any>);

impl Shader {
    pub fn new<P: Any>(program: P) -> Self {
        Self(Rc::new(program))
    }

    pub fn is<P: Any>(&self) -> Option<&P> {
        self.0.downcast_ref()
    }
}

/// What a renderer needs for a surface to be drawn with the shader of color: the program, and a way
/// to put it on the frame and take it off. It is the one thing that the renderers of sysdeck-wm
/// (the one of a card, and the one that draws on a card for another) differ in.
pub trait ColorDraws: Renderer {
    /// The shader, compiled once for each renderer; `None` if it has no GL under it or it did not compile.
    fn program(&mut self) -> Option<Shader>;

    /// Makes the draws of textures of `frame` use `shader` with `uniforms`.
    fn override_program(
        frame: &mut Self::Frame<'_, '_>,
        shader: &Shader,
        uniforms: Vec<Uniform<'static>>,
    );

    /// Puts the draws of `frame` back to what they were.
    fn clear_program(frame: &mut Self::Frame<'_, '_>);
}

/// The program of a renderer, compiled the first time and kept with its context: a shader that did not
/// compile is not tried again at every frame.
struct Compiled(Option<Shader>);

fn compiled(renderer: &mut GlesRenderer) -> Option<Shader> {
    if let Some(Compiled(shader)) = renderer.egl_context().user_data().get::<Compiled>() {
        return shader.clone();
    }
    let shader = renderer
        .compile_color_transform_shader()
        .map_err(|error| eprintln!("sysdeck-wm: the shader of color did not compile: {error}"))
        .ok()
        .map(Shader::new);
    renderer
        .egl_context()
        .user_data()
        .insert_if_missing(|| Compiled(shader.clone()));
    shader
}

fn override_on(frame: &mut GlesFrame<'_, '_>, shader: &Shader, uniforms: Vec<Uniform<'static>>) {
    if let Some(program) = shader.is::<GlesTexProgram>() {
        frame.override_default_tex_program(program.clone(), uniforms);
    }
}

impl ColorDraws for GlesRenderer {
    fn program(&mut self) -> Option<Shader> {
        compiled(self)
    }

    fn override_program(
        frame: &mut GlesFrame<'_, '_>,
        shader: &Shader,
        uniforms: Vec<Uniform<'static>>,
    ) {
        override_on(frame, shader, uniforms);
    }

    fn clear_program(frame: &mut GlesFrame<'_, '_>) {
        frame.clear_tex_program_override();
    }
}

/// The renderer that draws on a card and shows on another.
pub type Shared<'render, 'target> = MultiRenderer<
    'render,
    'target,
    GbmGlesBackend<GlesRenderer, DrmDeviceFd>,
    GbmGlesBackend<GlesRenderer, DrmDeviceFd>,
>;

impl ColorDraws for Shared<'_, '_> {
    fn program(&mut self) -> Option<Shader> {
        let renderer: &mut GlesRenderer = self.as_mut();
        compiled(renderer)
    }

    fn override_program(
        frame: &mut Self::Frame<'_, '_>,
        shader: &Shader,
        uniforms: Vec<Uniform<'static>>,
    ) {
        override_on(frame.as_mut(), shader, uniforms);
    }

    fn clear_program(frame: &mut Self::Frame<'_, '_>) {
        let frame: &mut GlesFrame<'_, '_> = frame.as_mut();
        frame.clear_tex_program_override();
    }
}

/// An element drawn with the shader of color. It has **no underlying storage**, so it is never scanned
/// out: the card cannot do the conversion.
pub struct Converted<R, E> {
    inner: E,
    shader: Shader,
    conversion: Conversion,
    renderer: std::marker::PhantomData<fn() -> R>,
}

impl<R, E> Converted<R, E> {
    pub fn new(inner: E, shader: Shader, conversion: Conversion) -> Self {
        Self {
            inner,
            shader,
            conversion,
            renderer: std::marker::PhantomData,
        }
    }
}

impl<R, E: Element> Element for Converted<R, E> {
    fn id(&self) -> &Id {
        self.inner.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.inner.current_commit()
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.inner.src()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.inner.geometry(scale)
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.inner.location(scale)
    }

    fn transform(&self) -> Transform {
        self.inner.transform()
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.inner.damage_since(scale, commit)
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        self.inner.opaque_regions(scale)
    }

    fn alpha(&self) -> f32 {
        self.inner.alpha()
    }

    fn kind(&self) -> Kind {
        self.inner.kind()
    }
}

impl<R: ColorDraws, E: RenderElement<R>> RenderElement<R> for Converted<R, E> {
    /// The program goes on for this draw and off after it, **also when the draw fails**: the next
    /// element of the frame is never drawn with the colors of this one.
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        let uniforms = color_transform_uniforms(&self.conversion);
        R::override_program(frame, &self.shader, uniforms);
        let drawn = self
            .inner
            .draw(frame, src, dst, damage, opaque_regions, cache);
        R::clear_program(frame);
        drawn
    }
}

render_elements! {
    /// A surface as it is, or with its colors converted.
    pub Drawn<R> where R: ImportAll + ImportMem + ColorDraws, R::TextureId: Texture;
    Plain=WaylandSurfaceRenderElement<R>,
    Converted=Converted<R, WaylandSurfaceRenderElement<R>>,
}

render_elements! {
    /// A picture of the compositor itself (a title) as it is, or with its colors converted.
    pub Picture<R> where R: ImportAll + ImportMem + ColorDraws, R::TextureId: Texture;
    Plain=MemoryRenderBufferRenderElement<R>,
    Converted=Converted<R, MemoryRenderBufferRenderElement<R>>,
}

/// A picture drawn as it is: the cursor, which is not converted yet.
impl<R: ImportAll + ImportMem + ColorDraws> From<MemoryRenderBufferRenderElement<R>>
    for super::elements::Element<R>
{
    fn from(element: MemoryRenderBufferRenderElement<R>) -> Self {
        Self::Title(Picture::Plain(element))
    }
}

/// The elements of a surface tree, each drawn as `how` says. A conversion with no shader to do it
/// (no GL under the renderer, or it did not compile) is drawn as it is: colors are never made wrong.
pub fn drawn<R, E, D>(renderer: &mut R, how: Draw, elements: Vec<E>) -> Vec<D>
where
    R: ColorDraws,
    D: From<E> + From<Converted<R, E>>,
{
    let converted = match how {
        Draw::Convert(conversion) => renderer.program().map(|shader| (shader, conversion)),
        Draw::AsIs => None,
    };
    elements
        .into_iter()
        .map(|element| match &converted {
            Some((shader, conversion)) => {
                Converted::new(element, shader.clone(), *conversion).into()
            }
            None => element.into(),
        })
        .collect()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod gl_tests;
