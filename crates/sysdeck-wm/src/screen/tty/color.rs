//! The table of gamma of each monitor, which the night light and the curve of a profile change
//! (`sysdeck-color`). It is the kernel's: the card applies it to what it sends, whatever is
//! drawn. A card with no table, or none of a size we know, is left as it is.

use std::time::Duration;

use sysdeck_color::{Ramp, after_matrix, minute_of_day};
use sysdeck_compositor::backend::drm::DrmDevice;
use sysdeck_compositor::reexports::calloop::LoopHandle;
use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::drm::control::{Device as ControlDevice, crtc};

use super::Tty;
use crate::app::App;
use crate::state::State;

/// How often the night light is looked at: its change is slow, a step a minute at most.
const EVERY: Duration = Duration::from_secs(30);

fn minute_now() -> u16 {
    let now = jiff::ZonedDateTime::now();
    let part = |n: i8| u8::try_from(n).unwrap_or(0);
    minute_of_day(part(now.hour()), part(now.minute()))
}

/// How many entries the table of this controller has; none if it has no table.
fn entries(drm: &DrmDevice, crtc: crtc::Handle) -> usize {
    let length = drm.get_crtc(crtc).map_or(0, |info| info.gamma_length());
    usize::try_from(length).unwrap_or(0)
}

/// Asks the clock to be looked at now and then, for the night light to follow the day.
pub fn follow_the_clock(events: &LoopHandle<'static, App>) {
    let timer = Timer::from_duration(EVERY);
    let inserted = events.insert_source(timer, |_, _, app| {
        app.on_tty(|screen, state| screen.tint(state));
        TimeoutAction::ToDuration(EVERY)
    });
    if let Err(error) = inserted {
        eprintln!("sysdeck-wm: the night light will not follow the clock: {error}");
    }
}

impl Tty {
    /// Gives each monitor the table its color asks for now. A monitor that has it already is
    /// not touched, and one that wants no change keeps the table it had.
    pub fn tint(&mut self, state: &State) {
        // Without the screen the kernel refuses; it is told again when it comes back.
        if !self.active {
            return;
        }
        self.set_gamuts();
        let minute = minute_now();
        for monitor in &mut self.monitors {
            let size = entries(self.outputs.device(), monitor.crtc);
            let name = monitor.output.name();
            let Some(mut ramp) = state.wishes.tints.ramp(&name, size, minute) else {
                continue;
            };
            // With the matrix in front, the table is seen from linear light.
            if monitor.corrected {
                ramp = after_matrix(&ramp);
            }
            if monitor.tinted.as_ref() == Some(&ramp) {
                continue;
            }
            // What was never changed and is not to be is not written.
            let untouched = monitor.tinted.is_none() && ramp.is_identity();
            if !untouched
                && let Err(error) = self.outputs.device().set_gamma(
                    monitor.crtc,
                    &ramp.red,
                    &ramp.green,
                    &ramp.blue,
                )
            {
                eprintln!("sysdeck-wm: the color of {name} was not set: {error}");
                // A matrix without its table would show the wrong colors: it goes too.
                if monitor.corrected {
                    super::gamut::clear(self.outputs.device(), monitor.crtc);
                    (monitor.corrected, monitor.gamut) = (false, None);
                }
            }
            monitor.tinted = Some(ramp);
        }
    }

    /// Puts the tables back as they were made: the card keeps the last one after we are gone.
    fn restore_tints(&mut self) {
        self.clear_gamuts();
        for monitor in &mut self.monitors {
            let changed = monitor
                .tinted
                .take()
                .is_some_and(|ramp| !ramp.is_identity());
            let plain = Ramp::new(entries(self.outputs.device(), monitor.crtc), None, [1.0; 3]);
            if let (true, Some(plain)) = (changed, plain) {
                let _ = self.outputs.device().set_gamma(
                    monitor.crtc,
                    &plain.red,
                    &plain.green,
                    &plain.blue,
                );
            }
        }
    }
}

impl Drop for Tty {
    fn drop(&mut self) {
        if self.active {
            self.restore_tints();
            for monitor in &mut self.monitors {
                monitor.leave_hdr();
            }
        }
    }
}
