//! What the client of the tests is told, written down in order.

use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_callback::{self, WlCallback},
    wl_compositor::WlCompositor,
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::XdgWmBase,
};

/// What the keyboard said, in order.
#[derive(Debug, PartialEq, Eq)]
pub enum Keyboard {
    Keymap(u32),
    Enter(u32),
    Leave(u32),
    Key {
        serial: u32,
        time: u32,
        key: u32,
        pressed: bool,
    },
    Modifiers {
        serial: u32,
        depressed: u32,
    },
    Repeat {
        rate: i32,
        delay: i32,
    },
}

/// What the output said, in order.
#[derive(Debug, PartialEq, Eq)]
pub enum Output {
    Geometry(String, String),
    Mode {
        flags: u32,
        width: i32,
        height: i32,
        refresh: i32,
    },
    Scale(i32),
    Name(String),
    Description(String),
    Done,
}

/// What the client of the tests saw.
#[derive(Default)]
pub struct Raw {
    /// The serial of the last `configure` of the window, and what the toplevel said with it.
    pub serial: Option<u32>,
    pub configured: Vec<(i32, i32, Vec<u32>)>,
    /// The buffers that were let go, and the time of each frame that was answered.
    pub released: usize,
    pub frames: Vec<u32>,
    pub keyboard: Vec<Keyboard>,
    pub output: Vec<Output>,
    pub capabilities: Option<u32>,
    pub seat_name: Option<String>,
}

delegate_noop!(Raw: ignore WlCompositor);
delegate_noop!(Raw: ignore WlSurface);
delegate_noop!(Raw: ignore wayland_client::protocol::wl_shm::WlShm);
delegate_noop!(Raw: ignore WlShmPool);
delegate_noop!(Raw: ignore XdgWmBase);
delegate_noop!(Raw: ignore wayland_client::protocol::wl_pointer::WlPointer);
delegate_noop!(Raw: ignore wayland_client::protocol::wl_touch::WlTouch);
delegate_noop!(Raw: ignore wayland_protocols::xdg::shell::client::xdg_positioner::XdgPositioner);
delegate_noop!(Raw: ignore wayland_protocols::xdg::shell::client::xdg_popup::XdgPopup);
delegate_noop!(Raw: ignore wayland_client::protocol::wl_region::WlRegion);

impl Dispatch<WlRegistry, GlobalListContents> for Raw {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgSurface, ()> for Raw {
    fn event(
        raw: &mut Self,
        _: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            raw.serial = Some(serial);
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Raw {
    fn event(
        raw: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure {
            width,
            height,
            states,
        } = event
        {
            let states = states
                .as_chunks::<4>()
                .0
                .iter()
                .map(|n| u32::from_ne_bytes(*n))
                .collect();
            raw.configured.push((width, height, states));
        }
    }
}

impl Dispatch<WlBuffer, ()> for Raw {
    fn event(
        raw: &mut Self,
        _: &WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_buffer::Event::Release) {
            raw.released += 1;
        }
    }
}

impl Dispatch<WlCallback, ()> for Raw {
    fn event(
        raw: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { callback_data } = event {
            raw.frames.push(callback_data);
        }
    }
}

impl Dispatch<WlSeat, ()> for Raw {
    fn event(
        raw: &mut Self,
        _: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_seat::Event::Capabilities { capabilities } => {
                raw.capabilities = Some(match capabilities {
                    WEnum::Value(value) => value.bits(),
                    WEnum::Unknown(bits) => bits,
                });
            }
            wl_seat::Event::Name { name } => raw.seat_name = Some(name),
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Raw {
    fn event(
        raw: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_keyboard::Event;
        let said = match event {
            Event::Keymap { size, .. } => Keyboard::Keymap(size),
            Event::Enter { serial, .. } => Keyboard::Enter(serial),
            Event::Leave { serial, .. } => Keyboard::Leave(serial),
            Event::Key {
                serial,
                time,
                key,
                state,
            } => Keyboard::Key {
                serial,
                time,
                key,
                pressed: matches!(state, WEnum::Value(wl_keyboard::KeyState::Pressed)),
            },
            Event::Modifiers {
                serial,
                mods_depressed,
                ..
            } => Keyboard::Modifiers {
                serial,
                depressed: mods_depressed,
            },
            Event::RepeatInfo { rate, delay } => Keyboard::Repeat { rate, delay },
            _ => return,
        };
        raw.keyboard.push(said);
    }
}

impl Dispatch<WlOutput, ()> for Raw {
    fn event(
        raw: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_output::Event;
        let said = match event {
            Event::Geometry { make, model, .. } => Output::Geometry(make, model),
            Event::Mode {
                flags,
                width,
                height,
                refresh,
            } => Output::Mode {
                flags: match flags {
                    WEnum::Value(value) => value.bits(),
                    WEnum::Unknown(bits) => bits,
                },
                width,
                height,
                refresh,
            },
            Event::Scale { factor } => Output::Scale(factor),
            Event::Name { name } => Output::Name(name),
            Event::Description { description } => Output::Description(description),
            Event::Done => Output::Done,
            _ => return,
        };
        raw.output.push(said);
    }
}
