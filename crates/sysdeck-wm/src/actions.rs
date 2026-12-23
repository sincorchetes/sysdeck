//! What a shortcut does once it was taken.

use std::env;
use std::ffi::{OsStr, OsString};

use crate::keys::Action;
use crate::state::State;

impl State {
    pub fn run(&mut self, action: Action) {
        let done = match action {
            Action::Focus(direction) => {
                if !self.desktop.focus(direction) {
                    self.focus_screen_towards(direction);
                }
                Ok(())
            }
            Action::Move(direction) => self.move_towards(direction),
            Action::Split(axis) => self.desktop.split(axis),
            Action::Layout(layout) => {
                self.desktop.set_layout(layout);
                Ok(())
            }
            Action::Show(number) => {
                self.show_workspace(number);
                Ok(())
            }
            Action::SendTo(number) => {
                self.desktop.send_to(number);
                Ok(())
            }
            Action::Float => {
                self.toggle_floating();
                Ok(())
            }
            Action::FocusMode => {
                self.desktop.toggle_focus();
                Ok(())
            }
            Action::Terminal => {
                self.open_terminal();
                Ok(())
            }
            Action::Session => {
                self.toggle_session_menu();
                Ok(())
            }
            Action::Launcher => {
                self.toggle_launcher();
                Ok(())
            }
            Action::Clipboard => {
                self.start(OsStr::new("sysdeck-clipboard-search"), &[]);
                // Nothing of the windows changed.
                return;
            }
            Action::Lock => {
                self.lock_screen();
                Ok(())
            }
            Action::Project => {
                self.project_screens();
                Ok(())
            }
            Action::Screenshot(shot) => {
                // Taken by the screen, which composes it, before anything moves.
                self.shot = Some(shot);
                self.needs_redraw = true;
                return;
            }
            Action::Record { sound } => {
                self.toggle_recording(sound);
                return;
            }
            Action::RecordWindow { sound } => {
                self.record_window(sound);
                return;
            }
            Action::RecordArea { sound } => {
                self.record_area(sound);
                return;
            }
            Action::PauseRecording => {
                self.pause_recording();
                return;
            }
            Action::Touchpad => {
                self.toggle_touchpad();
                return;
            }
            Action::Resize(direction) => {
                self.resize_tiled_by_key(direction);
                Ok(())
            }
            Action::ResizeMode(on) => {
                self.tile_resize.mode = on;
                // The border of the focused window says that the mode is on.
                self.needs_redraw = true;
                return;
            }
            Action::Size(sizing) => {
                // The screen is set up again when the file that says so is read.
                self.resize_screen(sizing);
                return;
            }
            Action::Mark(how) => {
                self.wait_for_mark(how);
                return;
            }
            Action::Marked(how, key) => {
                self.marked(how, key);
                Ok(())
            }
            Action::ToScratchpad => {
                self.put_in_scratchpad();
                Ok(())
            }
            Action::Scratchpad => {
                self.show_scratchpad();
                Ok(())
            }
            Action::Fullscreen => {
                self.desktop.toggle_fullscreen();
                Ok(())
            }
            Action::Sysdeck(flag, word) => {
                let arguments = [OsString::from(flag), OsString::from(word)];
                self.start(OsStr::new("sysdeck"), &arguments);
                // Nothing of the windows changed.
                return;
            }
            Action::PowerButton => {
                let arguments = [OsString::from("--power-button")];
                self.start(OsStr::new("sysdeck-sessiond"), &arguments);
                return;
            }
            Action::Close => {
                self.close_focused();
                Ok(())
            }
            Action::Quit => {
                self.stop.stop();
                Ok(())
            }
            Action::NextLayout => {
                self.next_layout();
                return;
            }
            Action::Step(step) => {
                // Changes the workspace and arranges the windows itself.
                self.step_workspace(step);
                return;
            }
            Action::Starts(starts) => {
                let (program, arguments) = starts.command();
                let arguments = arguments.map(OsString::from);
                self.start(OsStr::new(program), &arguments);
                // Nothing of the windows changed.
                return;
            }
            Action::Exec(at) => {
                self.run_exec(at);
                // Nothing of the windows changed.
                return;
            }
        };
        if let Err(refused) = done {
            eprintln!("sysdeck-wm: not done: {refused:?}");
        }
        self.arrange();
    }

    /// Starts the program a binding of `wm.conf` says, as any program is started here.
    fn run_exec(&self, at: usize) {
        if !crate::policy::current().user_programs {
            eprintln!("sysdeck-wm: a program of wm.conf was not started: the policy says no");
            return;
        }
        let Some((program, arguments)) =
            self.wmconf.conf().command(at).and_then(<[_]>::split_first)
        else {
            return;
        };
        let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
        self.start(OsStr::new(program), &arguments);
    }

    /// Asks the focused window to close: the client decides, and may ask the user first.
    fn close_focused(&self) {
        let window = self.desktop.focused().and_then(|id| self.windows.get(&id));
        if let Some(top) = window.and_then(|window| window.toplevel()) {
            top.send_close();
        }
    }

    /// Our own terminal, or the program `SYSDECK_WM_TERMINAL` names.
    fn open_terminal(&self) {
        match env::var_os("SYSDECK_WM_TERMINAL") {
            Some(terminal) => self.start(&terminal, &[]),
            None => self.start(
                OsStr::new("sysdeck-window"),
                &[OsString::from("--terminal")],
            ),
        }
    }
}
