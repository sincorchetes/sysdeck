//! Composing once more, into memory instead of the screen, and reading it back (screenshots,
//! with no pointer) or into the buffer of a program of the session (the pointer if it asks).

use std::error::Error;
use std::fmt::Display;
use std::time::Duration;

use sysdeck_compositor::backend::allocator::{Buffer as _, Fourcc};
use sysdeck_compositor::backend::renderer::damage::OutputDamageTracker;
use sysdeck_compositor::backend::renderer::element::Kind;
use sysdeck_compositor::backend::renderer::element::surface::render_elements_from_surface_tree;
use sysdeck_compositor::backend::renderer::gles::{GlesRenderer, GlesTexture};
use sysdeck_compositor::backend::renderer::{Bind, ExportMem, Offscreen};
use sysdeck_compositor::desktop::PopupManager;
use sysdeck_compositor::output::Output;
use sysdeck_compositor::utils::{
    Buffer, Clock, Logical, Monotonic, Physical, Point, Rectangle, Scale, Size, Transform,
};
use sysdeck_compositor::wayland::dmabuf::get_dmabuf;
use sysdeck_compositor::wayland::image_copy_capture::{CaptureFailureReason, Frame, SessionRef};

use sysdeck_wm_tree::WindowId;

use super::cursor::Cursor;
use super::elements::Element;
use super::{Painter, background_for};
use crate::capture::pixels::give_if_wanted;
use crate::capture::{Subject, pointer_in_window, subject_of};
use crate::color_management::Target;
use crate::state::State;

/// Takes the shot that was asked for, if one was and the policy lets the screen be seen.
pub fn if_asked(renderer: &mut GlesRenderer, painter: &mut Painter, state: &mut State) {
    let Some(shot) = state.allowed_shot(crate::policy::current()) else {
        return;
    };
    match compose(renderer, painter, state) {
        Ok((width, height, pixels)) => state.take_shot(shot, width, height, &pixels),
        Err(error) => eprintln!("sysdeck-wm: no screenshot: {error}"),
    }
}

/// Gives the pictures that programs of the session asked to see: each frame that waits for a
/// picture it has not had is drawn into the buffer of the card that came with it.
/// The pointer is drawn in the pictures of the sessions that asked for it, where we draw it
/// (`cursor`); while nested the host does, and it is not there.
pub fn serve(
    renderer: &mut GlesRenderer,
    painter: &mut Painter,
    mut cursor: Option<&mut Cursor>,
    state: &mut State,
) {
    // Nothing of what is behind the lock is shown, and a program waits for it to go.
    if state.lock.is_locked() {
        return;
    }
    let presented = Duration::from(Clock::<Monotonic>::new().now());
    for (session, frame) in state.capture.due() {
        let pointer = cursor.as_deref_mut().filter(|_| session.draw_cursor());
        match draw_into(renderer, painter, pointer, state, &session, &frame) {
            Ok(()) => {
                state.capture.note_served(&session);
                frame.success(Transform::Normal, None, presented);
            }
            Err(reason) => frame.fail(reason),
        }
    }
}

fn draw_into(
    renderer: &mut GlesRenderer,
    painter: &mut Painter,
    pointer: Option<&mut Cursor>,
    state: &State,
    session: &SessionRef,
    frame: &Frame,
) -> Result<(), CaptureFailureReason> {
    let subject = subject_of(state, &session.source()).ok_or(CaptureFailureReason::Stopped)?;
    let (output, (width, height)) = state
        .subject_pixels(&subject)
        .ok_or(CaptureFailureReason::Stopped)?;
    let told = session.current_constraints().map(|c| c.size);
    // What is seen changed its size since the program was told: it asks again with the new one.
    if size_changed(told, (width, height))
        && let Some(constraints) = state.capture.constraints_of_size((width, height))
    {
        session.update_constraints(constraints);
        return Err(CaptureFailureReason::BufferConstraints);
    }
    let mut buffer = get_dmabuf(&frame.buffer())
        .map_err(|_| CaptureFailureReason::BufferConstraints)?
        .clone();
    let format = buffer.format().code;
    let scale = output.current_scale().fractional_scale();
    let elements = match subject {
        Subject::Screen(_) => screen_elements(renderer, painter, pointer, state, &output)?,
        Subject::Window(id) => window_elements(renderer, pointer, state, id, scale)?,
    };
    let mut target = renderer.bind(&mut buffer).map_err(failed)?;
    let mut tracker = OutputDamageTracker::new((width, height), scale, Transform::Normal);
    let drawn = tracker
        .render_output(
            renderer,
            &mut target,
            0,
            &elements,
            background_for(state, &output, Target::Picture),
        )
        .map_err(failed)?;
    // The program reads it as soon as it is told: the card has to be done.
    drawn.sync.wait().map_err(failed)?;
    // On a card whose buffers the portal cannot read, it is read back here and sent.
    give_if_wanted(renderer, &target, state, frame, (width, height), format)
}

/// What is drawn for a screen: the pointer first, which is on top, and then all of it.
fn screen_elements(
    renderer: &mut GlesRenderer,
    painter: &mut Painter,
    pointer: Option<&mut Cursor>,
    state: &State,
    output: &Output,
) -> Result<Vec<Element<GlesRenderer>>, CaptureFailureReason> {
    let mut elements = match pointer {
        Some(cursor) => cursor.over(renderer, state, output).map_err(failed)?,
        None => Vec::new(),
    };
    elements.extend(
        painter
            .elements_for(renderer, state, output, Target::Picture)
            .map_err(failed)?,
    );
    Ok(elements)
}

/// What is drawn for a window: its own surfaces, with the corner of what the program says is
/// its geometry at the corner of the picture, and the menus it opened where they fall inside it;
/// the pointer on top if it is over the window and the session asked for it. Nothing of what is
/// around it.
fn window_elements(
    renderer: &mut GlesRenderer,
    pointer: Option<&mut Cursor>,
    state: &State,
    id: WindowId,
    scale: f64,
) -> Result<Vec<Element<GlesRenderer>>, CaptureFailureReason> {
    let window = state
        .windows
        .get(&id)
        .ok_or(CaptureFailureReason::Stopped)?;
    let top = window.toplevel().ok_or(CaptureFailureReason::Stopped)?;
    let corner = window.geometry().loc;
    let physical = |at: Point<i32, Logical>| -> Point<i32, Physical> {
        at.to_physical_precise_round(Scale::from(scale))
    };
    let mut elements = Vec::new();
    if let Some(cursor) = pointer {
        let pointer_at = state.seat.get_pointer().map(|p| p.current_location());
        let over = pointer_at
            .zip(state.space.element_location(window))
            .and_then(|(pointer, origin)| {
                pointer_in_window(pointer, origin, window.geometry().size)
            });
        if let Some(at) = over {
            let image = &state.cursor;
            elements.extend(
                cursor
                    .elements(renderer, image, at, scale)
                    .map_err(failed)?,
            );
        }
    }
    // The menus are counted from the corner of the geometry, as on the screen, and are on top.
    for (popup, offset) in PopupManager::popups_for_surface(top.wl_surface()) {
        // Places inside a window: this cannot overflow.
        #[allow(clippy::arithmetic_side_effects)]
        let at = offset - popup.geometry().loc;
        elements.extend(
            render_elements_from_surface_tree::<_, Element<GlesRenderer>>(
                renderer,
                popup.wl_surface(),
                physical(at),
                Scale::from(scale),
                1.0,
                Kind::Unspecified,
            ),
        );
    }
    // The surface starts before its geometry: it is moved back so that the geometry is at 0, 0.
    let origin: Point<i32, Logical> = (corner.x.saturating_neg(), corner.y.saturating_neg()).into();
    let surfaces = render_elements_from_surface_tree::<_, Element<GlesRenderer>>(
        renderer,
        top.wl_surface(),
        physical(origin),
        Scale::from(scale),
        1.0,
        Kind::Unspecified,
    );
    elements.extend(surfaces);
    Ok(elements)
}

fn failed(error: impl Display) -> CaptureFailureReason {
    eprintln!("sysdeck-wm: a picture of the screen was not given: {error}");
    CaptureFailureReason::Unknown
}

fn compose(
    renderer: &mut GlesRenderer,
    painter: &mut Painter,
    state: &State,
) -> Result<(u32, u32, Vec<u8>), Box<dyn Error>> {
    let output = state.current_output().ok_or("there is no screen")?;
    // The picture has the pixels of the screen, whatever its scale.
    let (width, height) = crate::monitors::pixels_of(output).ok_or("there is no screen")?;
    let size: Size<i32, Buffer> = (width, height).into();
    let scale = output.current_scale().fractional_scale();
    let elements = painter.elements_for(renderer, state, output, Target::Picture)?;
    let mut target: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, size)?;
    let mut framebuffer = renderer.bind(&mut target)?;
    OutputDamageTracker::new((width, height), scale, Transform::Normal).render_output(
        renderer,
        &mut framebuffer,
        0,
        &elements,
        background_for(state, output, Target::Picture),
    )?;
    let mapping =
        renderer.copy_framebuffer(&framebuffer, Rectangle::from_size(size), Fourcc::Abgr8888)?;
    let pixels = renderer.map_texture(&mapping)?.to_vec();
    Ok((u32::try_from(width)?, u32::try_from(height)?, pixels))
}

/// Whether the screen is another size than the one a program was told.
fn size_changed(told: Option<Size<i32, Buffer>>, now: (i32, i32)) -> bool {
    told != Some(now.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_the_same_only_if_both_sides_are() {
        let told = Some(Size::<i32, Buffer>::from((1920, 1080)));
        assert!(!size_changed(told, (1920, 1080)));
        assert!(size_changed(told, (1920, 1081)));
        assert!(size_changed(told, (1919, 1080)));
        assert!(size_changed(told, (1080, 1920)));
    }

    #[test]
    fn a_program_that_was_told_nothing_is_told_the_size() {
        assert!(size_changed(None, (1920, 1080)));
    }
}
