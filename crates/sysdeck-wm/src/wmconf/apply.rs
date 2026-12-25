//! Giving the compositor what `wm.conf` says of the keyboard and the pointers, when the file is
//! first read and each time it changes.

use sysdeck_compositor::input::keyboard::XkbConfig;
use sysdeck_compositor::reexports::input::Device;

use sysdeck_compositor::utils::{Logical, Point};
use sysdeck_wm_tree::{OutputId, WorkspaceNumber};

use super::input::Keyboard;
use crate::monitors;
use crate::state::State;

/// What the keyboard needs of what the file says; what is not said is the default of xkb, which
/// is the environment (`XKB_DEFAULT_*`) and then the system's.
fn xkb(keyboard: &Keyboard) -> Option<XkbConfig<'_>> {
    let said = [&keyboard.layout, &keyboard.variant, &keyboard.options];
    said.iter().any(|value| value.is_some()).then(|| XkbConfig {
        layout: keyboard.layout.as_deref().unwrap_or(""),
        variant: keyboard.variant.as_deref().unwrap_or(""),
        options: keyboard.options.clone(),
        ..XkbConfig::default()
    })
}

impl State {
    /// Looks at the file, now and then, and gives the keyboard and the pointers what it says if
    /// that is another thing than it said.
    pub fn reload_wmconf(&mut self) {
        let Some(file) = self.wmconf_file() else {
            return;
        };
        if self.wmconf.refresh(&file) {
            self.apply_input();
            if self.place_homes() {
                self.arrange();
            }
        }
    }

    /// The screen that `wm.conf` says workspace `number` is shown on, if it is there now.
    fn home_of(&self, number: WorkspaceNumber) -> Option<OutputId> {
        let homes = &self.wmconf.conf().behavior().homes;
        let (_, name) = homes.iter().find(|(known, _)| *known == number)?;
        let screen = self.space.outputs().find(|output| output.name() == *name)?;
        monitors::id_of(screen)
    }

    /// Shows each workspace on the screen the file says, for the screens that are there. Says
    /// whether there was any to place.
    pub fn place_homes(&mut self) -> bool {
        let homes: Vec<WorkspaceNumber> = self
            .wmconf
            .conf()
            .behavior()
            .homes
            .iter()
            .map(|(number, _)| *number)
            .collect();
        let mut placed = false;
        for number in homes {
            if let Some(screen) = self.home_of(number) {
                placed |= self.desktop.show_on(screen, number);
            }
        }
        placed
    }

    /// Shows a workspace: on its own screen if `wm.conf` says which and it is there, and then
    /// the keyboard goes there; else where the keyboard is.
    pub fn show_workspace(&mut self, number: WorkspaceNumber) {
        match self.home_of(number) {
            Some(screen) if self.desktop.show_on(screen, number) => {
                self.desktop.focus_output(screen);
            }
            _ => self.desktop.show(number),
        }
    }

    /// With `focus-follows-mouse`, the window the pointer moved onto takes the focus. Never while
    /// a window is held or a client has the pointer, nor behind the lock.
    pub fn focus_follows(&mut self, location: Point<f64, Logical>) {
        let following = self.wmconf.conf().behavior().focus_follows_mouse;
        let grabbed = self
            .seat
            .get_pointer()
            .is_none_or(|pointer| pointer.is_grabbed());
        if !following || grabbed || self.drag.is_some() || self.lock.is_locked() {
            return;
        }
        if let Some(window) = self.hit(location).window
            && self.desktop.focused() != Some(window)
        {
            self.focus_hit(Some(window), location);
        }
    }

    fn apply_input(&mut self) {
        let input = self.wmconf.conf().input().clone();
        if let Some(keyboard) = self.seat.get_keyboard() {
            if let Some(config) = xkb(&input.keyboard)
                && let Err(error) = keyboard.set_xkb_config(self, config)
            {
                eprintln!("sysdeck-wm: the layouts of wm.conf were not taken: {error:?}");
            }
            if let Some((rate, delay)) = input.keyboard.repeat {
                keyboard.change_repeat_info(rate, delay);
            }
        }
        self.pointers.apply_all(&input);
    }

    /// Starts the programs the file says (`exec`), as any program is started here. Once, when
    /// the session starts: a file that changes later does not start them again.
    pub fn run_autostart(&mut self) {
        if !crate::policy::current().user_programs {
            eprintln!("sysdeck-wm: the programs of wm.conf were not started: the policy says no");
            return;
        }
        let programs = self.wmconf.conf().startup().to_vec();
        for words in &programs {
            let Some((program, arguments)) = words.split_first() else {
                continue;
            };
            let arguments: Vec<std::ffi::OsString> =
                arguments.iter().map(std::ffi::OsString::from).collect();
            self.start(std::ffi::OsStr::new(program), &arguments);
        }
    }

    /// A pointer or a touchpad came: it gets the settings of the file.
    pub fn pointer_added(&mut self, device: Device) {
        self.reload_wmconf();
        let input = self.wmconf.conf().input().clone();
        self.pointers.add(device, &input);
    }

    pub fn pointer_removed(&mut self, device: &Device) {
        self.pointers.remove(device);
    }

    /// The next layout of the keyboard, for a keyboard with more than one.
    pub fn next_layout(&mut self) {
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.with_xkb_state(self, |mut context| context.cycle_next_layout());
        }
    }
}
