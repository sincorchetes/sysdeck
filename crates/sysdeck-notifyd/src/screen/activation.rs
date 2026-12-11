//! Letting the program of a clicked notification come forward (`xdg-activation`): the
//! compositor gives a token for the click, and the program is handed it with the action.

use smithay_client_toolkit::activation::{ActivationHandler, RequestDataExt};
use smithay_client_toolkit::delegate_activation;
use smithay_client_toolkit::reexports::client::protocol::{wl_seat, wl_surface};
use smithay_client_toolkit::shell::WaylandSurface;

use super::{Place, Screen};
use crate::bus::Outcome;
use crate::paint;
use crate::store::Why;

/// Which notification a token was asked for, and the click that asked.
pub struct Click {
    pub id: u32,
    pub seat_and_serial: Option<(wl_seat::WlSeat, u32)>,
    pub surface: wl_surface::WlSurface,
}

impl RequestDataExt for Click {
    fn app_id(&self) -> Option<&str> {
        None
    }

    fn seat_and_serial(&self) -> Option<(&wl_seat::WlSeat, u32)> {
        let (seat, serial) = self.seat_and_serial.as_ref()?;
        Some((seat, *serial))
    }

    fn surface(&self) -> Option<&wl_surface::WlSurface> {
        Some(&self.surface)
    }
}

impl Screen {
    /// A click at `y` on the pile closes the box there.
    pub fn click(&mut self, surface: &wl_surface::WlSurface, y: f64, serial: u32) {
        let pile = self
            .surfaces
            .iter()
            .any(|s| s.place == Place::Pile && s.layer.wl_surface() == surface);
        let spans: Vec<_> = self.shown.iter().map(|(span, ..)| *span).collect();
        let found = paint::at(&spans, y).filter(|_| pile);
        let Some(&(_, id, clickable)) = found.and_then(|at| self.shown.get(at)) else {
            return;
        };
        if self.store.remove(id) {
            if clickable {
                let seat = self.seats.seats().next();
                self.clicked(Click {
                    id,
                    seat_and_serial: seat.map(|seat| (seat, serial)),
                    surface: surface.clone(),
                });
            } else {
                self.tell(Outcome::Closed(id, Why::Dismissed));
            }
            self.dirty = true;
        }
    }

    /// A notification with something to do was clicked: its program is told, with a token if
    /// the compositor gives one, and then that it is gone.
    pub fn clicked(&mut self, click: Click) {
        match &self.activation {
            Some(activation) => activation.request_token_with_data(&self.queue, click),
            None => self.acted(click.id, None),
        }
    }

    fn acted(&mut self, id: u32, token: Option<String>) {
        self.tell(Outcome::Clicked(id, token));
        self.tell(Outcome::Closed(id, Why::Dismissed));
    }
}

impl ActivationHandler for Screen {
    type RequestData = Click;

    fn new_token(&mut self, token: String, data: &Click) {
        self.acted(data.id, Some(token));
    }
}

delegate_activation!(Screen, Click);
