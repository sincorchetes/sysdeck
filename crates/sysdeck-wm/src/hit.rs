//! What is under a point of the screen, in the order it is drawn: menus, floating windows,
//! tiled windows and their titles.

use sysdeck_compositor::desktop::space::SpaceElement;
use sysdeck_compositor::desktop::utils::under_from_surface_tree;
use sysdeck_compositor::desktop::{Window, WindowSurfaceType};
use sysdeck_compositor::reexports::wayland_server::protocol::wl_surface::WlSurface;
use sysdeck_compositor::utils::{Logical, Point};
use sysdeck_wm_tree::WindowId;

use crate::fitting::Fit;
use crate::monitors::id_of;
use crate::scaled::Scaled;
use crate::state::State;
use crate::tiling::tile;

pub struct Hit {
    pub window: Option<WindowId>,
    /// The surface of a client there, and where that surface starts as it is seen.
    pub surface: Option<(WlSurface, Point<f64, Logical>)>,
    pub on_title: bool,
    /// By how much what the surface draws is seen larger or smaller (`fitting.rs`).
    pub scale: f64,
}

impl Default for Hit {
    fn default() -> Self {
        Self {
            window: None,
            surface: None,
            on_title: false,
            scale: 1.0,
        }
    }
}

impl Hit {
    /// The surface as the pointer has it: with the scale it is seen by.
    pub fn pointed(&self) -> Option<(Scaled, Point<f64, Logical>)> {
        let (surface, origin) = self.surface.clone()?;
        Some((Scaled::new(surface, self.scale), origin))
    }
}

/// A point of the screen as the window that is shown at `fit` has it.
fn seen_by(fit: Option<Fit>, at: Point<f64, Logical>) -> Point<f64, Logical> {
    fit.map_or(at, |fit| fit.to_window(at))
}

/// Where a point of a window is on the screen, if the window is shown at `fit`.
fn shown_at(fit: Option<Fit>, at: Point<f64, Logical>) -> Point<f64, Logical> {
    fit.map_or(at, |fit| fit.to_screen(at))
}

// Points inside the screen, in logical pixels: these sums cannot overflow.
#[allow(clippy::arithmetic_side_effects)]
impl State {
    pub fn hit(&self, at: Point<f64, Logical>) -> Hit {
        if self.lock.is_locked() {
            return self.lock_hit(at);
        }
        let fits = self.fits();
        self.menu_hit(at, &fits)
            .or_else(|| self.layer_hit(at))
            .or_else(|| self.floating_hit(at, &fits))
            .or_else(|| self.tiled_hit(at, &fits))
            .unwrap_or_default()
    }

    /// Behind the lock there is nothing to point at.
    fn lock_hit(&self, at: Point<f64, Logical>) -> Hit {
        let surface = self.output_at(at).and_then(|output| {
            let origin = self.space.output_geometry(output)?.loc;
            let surface = self.lock.surface_on(id_of(output)?)?;
            Some((surface.clone(), origin.to_f64()))
        });
        Hit {
            surface,
            ..Hit::default()
        }
    }

    fn menu_hit(&self, at: Point<f64, Logical>, fits: &[(WindowId, Fit)]) -> Option<Hit> {
        self.space.elements().rev().find_map(|window| {
            let origin = self.origin_of(window)?;
            let fit = self.fit_for(fits, window);
            let kinds = WindowSurfaceType::POPUP | WindowSurfaceType::SUBSURFACE;
            let (surface, offset) =
                window.surface_under(seen_by(fit, at) - origin.to_f64(), kinds)?;
            Some(Hit {
                window: self.id_of(window),
                surface: Some((surface, shown_at(fit, (offset + origin).to_f64()))),
                on_title: false,
                scale: fit.map_or(1.0, |fit| fit.scale),
            })
        })
    }

    /// The bar takes the pointer but never the keyboard: it is no window.
    fn layer_hit(&self, at: Point<f64, Logical>) -> Option<Hit> {
        self.layer_surfaces(self.output_at(at)?)
            .into_iter()
            .find_map(|(surface, origin)| {
                let (under, place) =
                    under_from_surface_tree(&surface, at, origin, WindowSurfaceType::ALL)?;
                Some(Hit {
                    surface: Some((under, place.to_f64())),
                    ..Hit::default()
                })
            })
    }

    fn floating_hit(&self, at: Point<f64, Logical>, fits: &[(WindowId, Fit)]) -> Option<Hit> {
        let scene = self.scene();
        let id = scene
            .windows
            .iter()
            .rev()
            .filter(|placed| placed.floating && Some(placed.window) != self.toplevel_drag.window())
            .map(|placed| placed.window)
            .find(|id| {
                let area = self.desktop.floating_area(*id);
                area.is_some_and(|area| tile(area).to_f64().contains(at))
            })?;
        let window = self.windows.get(&id);
        let fit = window.and_then(|window| self.fit_for(fits, window));
        let surface = window.and_then(|window| self.surface_of(window, at, fit));
        let on_title = scene
            .titles
            .iter()
            .any(|title| title.window == id && tile(title.area).to_f64().contains(at));
        Some(Hit {
            window: Some(id),
            surface,
            on_title,
            scale: fit.map_or(1.0, |fit| fit.scale),
        })
    }

    fn tiled_hit(&self, at: Point<f64, Logical>, fits: &[(WindowId, Fit)]) -> Option<Hit> {
        if let Some((window, origin, fit)) = self.element_under_but_dragged(at, fits) {
            let kinds = WindowSurfaceType::ALL;
            let surface = window.surface_under(seen_by(fit, at) - origin.to_f64(), kinds);
            return Some(Hit {
                window: self.id_of(window),
                surface: surface
                    .map(|(surface, offset)| (surface, shown_at(fit, (offset + origin).to_f64()))),
                on_title: false,
                scale: fit.map_or(1.0, |fit| fit.scale),
            });
        }
        self.title_at(at).map(|window| Hit {
            window: Some(window),
            surface: None,
            on_title: true,
            ..Hit::default()
        })
    }

    /// The window under a point, but for the one that follows the pointer in a drag, which
    /// does not take part in the choice of what is under it (`xdg-toplevel-drag`).
    fn element_under_but_dragged(
        &self,
        at: Point<f64, Logical>,
        fits: &[(WindowId, Fit)],
    ) -> Option<(&Window, Point<i32, Logical>, Option<Fit>)> {
        let dragged = self.toplevel_drag.window();
        self.space.elements().rev().find_map(|window| {
            if dragged.is_some() && self.id_of(window) == dragged {
                return None;
            }
            // A window shown scaled is where it is seen, not where it is.
            let fit = self.fit_for(fits, window);
            let seen = seen_by(fit, at);
            if !self.space.element_bbox(window)?.to_f64().contains(seen) {
                return None;
            }
            let origin = self.origin_of(window)?;
            window
                .is_in_input_region(&(seen - origin.to_f64()))
                .then_some((window, origin, fit))
        })
    }

    /// Where the surface of a window starts, shadows it may draw included.
    fn origin_of(&self, window: &Window) -> Option<Point<i32, Logical>> {
        let location = self.space.element_location(window)?;
        Some(location - window.geometry().loc)
    }

    fn surface_of(
        &self,
        window: &Window,
        at: Point<f64, Logical>,
        fit: Option<Fit>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let origin = self.origin_of(window)?;
        let (surface, offset) =
            window.surface_under(seen_by(fit, at) - origin.to_f64(), WindowSurfaceType::ALL)?;
        Some((surface, shown_at(fit, (offset + origin).to_f64())))
    }

    fn id_of(&self, window: &Window) -> Option<WindowId> {
        self.window_of(window.toplevel()?.wl_surface())
    }
}
