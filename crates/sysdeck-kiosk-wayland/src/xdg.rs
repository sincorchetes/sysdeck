//! `xdg_wm_base`: the window of the client. There is one, it fills the output, and what it commits is
//! what is shown.

use wayland_protocols::xdg::shell::server::{
    xdg_positioner::{self, XdgPositioner},
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, State as ToplevelState, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_server::protocol::{wl_shm, wl_surface::WlSurface};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use super::compositor::{SurfaceData, release};
use super::shm::BufferData;
use super::{State, Window};
use crate::damage::Rect;

/// The window base asks nothing of its client, so it keeps nothing.
impl GlobalDispatch<XdgWmBase, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<XdgWmBase>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &XdgWmBase,
        request: xdg_wm_base::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_wm_base::Request::GetXdgSurface { id, surface } => {
                data.init(id, surface);
            }
            // A positioner only says where a popup goes: it is harmless, and what is refused is the popup.
            xdg_wm_base::Request::CreatePositioner { id } => {
                data.init(id, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<XdgPositioner, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &XdgPositioner,
        _: xdg_positioner::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<XdgSurface, WlSurface> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        shell: &XdgSurface,
        request: xdg_surface::Request,
        surface: &WlSurface,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            xdg_surface::Request::GetToplevel { id } => {
                if state.window.is_some() {
                    shell.post_error(
                        xdg_surface::Error::AlreadyConstructed,
                        "only one window is offered",
                    );
                    return;
                }
                let toplevel = data.init(id, ());
                state.window = Some(Window {
                    surface: surface.clone(),
                    shell: shell.clone(),
                    toplevel,
                    sent: 0,
                    acked: false,
                });
                state.configure();
                state.focus_keyboards();
            }
            xdg_surface::Request::GetPopup { .. } => {
                shell.post_error(
                    xdg_surface::Error::AlreadyConstructed,
                    "popups are not offered",
                );
            }
            xdg_surface::Request::AckConfigure { serial } => state.acknowledged(shell, serial),
            _ => {}
        }
    }
}

impl Dispatch<XdgToplevel, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        toplevel: &XdgToplevel,
        request: xdg_toplevel::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // The window is as big as the output and has no title bar: what the client asks of its
        // size, its place or its state is not for it to decide.
        if matches!(request, xdg_toplevel::Request::Destroy)
            && state
                .window
                .as_ref()
                .is_some_and(|w| w.toplevel == *toplevel)
        {
            state.window = None;
        }
    }
}

/// Whether `serial` comes after the last one that was `sent`: the serials go round, so a number is
/// after another if it is less than half of the range ahead of it. One that is behind is an answer to
/// an old `configure`, which is not wrong.
pub(crate) fn never_sent(sent: u32, serial: u32) -> bool {
    let ahead = serial.wrapping_sub(sent);
    ahead != 0 && ahead < u32::MAX / 2
}

impl State {
    /// Tells the client the size of its window and that it is fullscreen and active.
    pub(crate) fn configure(&mut self) {
        let serial = self.next_serial();
        let (width, height) = (self.mode.width, self.mode.height);
        let Some(window) = self.window.as_mut() else {
            return;
        };
        let states: Vec<u8> = [ToplevelState::Fullscreen, ToplevelState::Activated]
            .into_iter()
            .flat_map(|state| u32::from(state).to_ne_bytes())
            .collect();
        window.toplevel.configure(
            i32::try_from(width).unwrap_or(i32::MAX),
            i32::try_from(height).unwrap_or(i32::MAX),
            states,
        );
        window.shell.configure(serial);
        window.sent = serial;
    }

    /// The client says it has seen a `configure`.
    fn acknowledged(&mut self, shell: &XdgSurface, serial: u32) {
        let Some(window) = self.window.as_mut().filter(|w| w.shell == *shell) else {
            return;
        };
        if serial == window.sent {
            window.acked = true;
        } else if never_sent(window.sent, serial) {
            // A serial that was never sent.
            shell.post_error(
                xdg_surface::Error::InvalidSerial,
                "that serial was not sent",
            );
        }
    }
}

/// A surface commits: if it is the window, what it attached is shown.
pub fn commit(state: &mut State, surface: &WlSurface, data: &SurfaceData) {
    let committed = data.take();
    let is_window = state.window.as_ref().is_some_and(|w| w.surface == *surface);
    if !is_window {
        if let Some(Some(buffer)) = &committed.buffer {
            release(buffer);
        }
        for callback in committed.callbacks {
            callback.done(state.now());
        }
        return;
    }
    let mut shown = None;
    match committed.buffer {
        Some(Some(buffer)) => {
            if let Some(window) = state.window.as_ref().filter(|w| !w.acked) {
                window.shell.post_error(
                    xdg_surface::Error::UnconfiguredBuffer,
                    "a buffer was attached before the configure was answered",
                );
                return;
            }
            shown = state.show(&buffer, committed.damage);
            release(&buffer);
        }
        Some(None) => state.clear(),
        None => {}
    }
    let _ = shown;
    let now = state.now();
    for callback in committed.callbacks {
        callback.done(now);
    }
}

/// A surface goes: if it was the window, there is none.
pub fn destroyed(state: &mut State, surface: &WlSurface) {
    if state.window.as_ref().is_some_and(|w| w.surface == *surface) {
        state.window = None;
    }
}

impl State {
    /// Copies what changed of `buffer` into the picture and shows it.
    fn show(
        &mut self,
        buffer: &wayland_server::protocol::wl_buffer::WlBuffer,
        damage: Option<Vec<Rect>>,
    ) -> Option<()> {
        let data = buffer.data::<BufferData>()?;
        let size = (data.width, data.height);
        let damage = damage
            .filter(|damage| !damage.is_empty())
            .unwrap_or_else(|| vec![Rect::full(size)]);
        let output = (self.mode.width, self.mode.height);
        let stride = self.stride();
        let mut shown = Vec::with_capacity(damage.len());
        let mut line = Vec::new();
        for rect in damage {
            let rect = rect.clamped(output).clamped(size);
            let rect = match data.read(rect, &mut line) {
                Ok(rect) => rect,
                Err(_) => {
                    data.pool.post_error(
                        wl_shm::Error::InvalidFd,
                        "the file of the picture is shorter than the pool said",
                    );
                    self.fail("a picture was cut short".to_owned());
                    return None;
                }
            };
            if rect.is_empty() {
                continue;
            }
            self.paste(rect, &line, stride);
            shown.push(rect);
        }
        if let Err(error) = self.presenter.present(&self.picture, stride, &shown) {
            self.fail(format!("showing the picture: {error}"));
        }
        Some(())
    }

    /// Writes rows of `rect.w` pixels, one after the other, at `rect` of the picture.
    fn paste(&mut self, rect: Rect, rows: &[u8], stride: usize) {
        let row = usize::try_from(rect.w).unwrap_or(0).saturating_mul(4);
        let x = usize::try_from(rect.x).unwrap_or(0).saturating_mul(4);
        for (n, source) in rows.chunks_exact(row.max(1)).enumerate() {
            let y = usize::try_from(rect.y).unwrap_or(0).saturating_add(n);
            let start = y.saturating_mul(stride).saturating_add(x);
            if let Some(to) = self.picture.get_mut(start..start.saturating_add(row)) {
                to.copy_from_slice(source);
            }
        }
    }

    /// No picture: the output is black.
    fn clear(&mut self) {
        self.picture.fill(0);
        let all = [Rect::full((self.mode.width, self.mode.height))];
        let stride = self.stride();
        if let Err(error) = self.presenter.present(&self.picture, stride, &all) {
            self.fail(format!("showing the picture: {error}"));
        }
    }
}
