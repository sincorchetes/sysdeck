//! Composing once more, into memory instead of the screen, and reading it back (screenshots,
//! with no pointer) or into the buffer of a program of the session (the pointer if it asks).

use std::error::Error;
use std::fmt::Display;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::utils::{Buffer, Clock, Monotonic, Rectangle, Size, Transform};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::image_copy_capture::{CaptureFailureReason, Frame, SessionRef};

use super::cursor::Cursor;
use super::{Painter, background};
use crate::capture::output_of;
use crate::state::State;

/// Takes the shot that was asked for, if one was.
pub fn if_asked(renderer: &mut GlesRenderer, painter: &mut Painter, state: &mut State) {
    let Some(shot) = state.shot.take() else {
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
    let output = output_of(&session.source()).ok_or(CaptureFailureReason::Stopped)?;
    let mode = output.current_mode().ok_or(CaptureFailureReason::Stopped)?;
    let told = session.current_constraints().map(|c| c.size);
    // The screen changed its size since the program was told: it asks again with the new one.
    if size_changed(told, (mode.size.w, mode.size.h))
        && let Some(constraints) = state.capture.constraints_for(&output)
    {
        session.update_constraints(constraints);
        return Err(CaptureFailureReason::BufferConstraints);
    }
    let mut buffer = get_dmabuf(&frame.buffer())
        .map_err(|_| CaptureFailureReason::BufferConstraints)?
        .clone();
    let scale = output.current_scale().fractional_scale();
    // The pointer first: what comes first is on top.
    let mut elements = match pointer {
        Some(cursor) => cursor.over(renderer, state, &output).map_err(failed)?,
        None => Vec::new(),
    };
    elements.extend(painter.elements(renderer, state, &output).map_err(failed)?);
    let mut target = renderer.bind(&mut buffer).map_err(failed)?;
    let mut tracker =
        OutputDamageTracker::new((mode.size.w, mode.size.h), scale, Transform::Normal);
    let drawn = tracker
        .render_output(renderer, &mut target, 0, &elements, background(state))
        .map_err(failed)?;
    // The program reads it as soon as it is told: the card has to be done.
    drawn.sync.wait().map_err(failed)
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
    let mode = output.current_mode().ok_or("there is no screen")?;
    let (width, height) = (mode.size.w, mode.size.h);
    let size: Size<i32, Buffer> = (width, height).into();
    let scale = output.current_scale().fractional_scale();
    let elements = painter.elements(renderer, state, output)?;
    let mut target: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, size)?;
    let mut framebuffer = renderer.bind(&mut target)?;
    OutputDamageTracker::new((width, height), scale, Transform::Normal).render_output(
        renderer,
        &mut framebuffer,
        0,
        &elements,
        background(state),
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
