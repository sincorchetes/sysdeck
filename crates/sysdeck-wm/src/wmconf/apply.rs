//! Giving the compositor what `wm.conf` says of the keyboard and the pointers, when the file is
//! first read and each time it changes.

use smithay::input::keyboard::XkbConfig;
use smithay::reexports::input::Device;

use super::input::Keyboard;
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
