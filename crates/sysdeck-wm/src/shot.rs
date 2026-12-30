//! Screenshots. The picture is taken here, where it is composed, and handed to a program we
//! start for it, in a file only the user can read that it removes at once: no protocol lets any
//! other program see the screen.

use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use sysdeck_wm_tree::{Rect, Scene};

use crate::client::ClientState;
use crate::monitors::percent_of;
use crate::policy::Policy;
use crate::state::State;

mod cut;
use cut::cut;

const PROGRAM: &str = "sysdeck-shot";

/// What of the screen a key asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shot {
    /// The part the user drags over.
    Area,
    Screen,
    /// The window with the focus, its title with it.
    Window,
    /// The part the user drags over, to record it: it is told, not kept.
    PickArea,
}

impl State {
    /// Takes the picture just composed: `pixels` are red, green, blue and alpha.
    pub fn take_shot(&mut self, shot: Shot, width: u32, height: u32, pixels: &[u8]) {
        if let Err(error) = self.hand_over(shot, width, height, pixels) {
            eprintln!("sysdeck-wm: no screenshot: {error}");
        }
    }

    /// The shot that was asked for, taken out, if `policy` lets the screen be seen. One that it
    /// forbids is dropped before anything is composed, and told; so is the part that a
    /// recording waited for, which could not see the screen either.
    pub fn allowed_shot(&mut self, policy: Policy) -> Option<Shot> {
        let shot = self.shot.take()?;
        if policy.screen_capture {
            return Some(shot);
        }
        eprintln!("sysdeck-wm: no screenshot: the policy says that nothing sees the screen");
        if shot == Shot::PickArea {
            self.pending_area = None;
        }
        None
    }

    // The arguments built here (`FILE`, `--select`, `--pick`, `--crop X Y W H`) are read by
    // `crates/sysdeck-shot/src/cli.rs`, in another workspace: no test crosses the two, so a change
    // here is a change there, and the other way round.
    fn hand_over(&mut self, shot: Shot, width: u32, height: u32, pixels: &[u8]) -> io::Result<()> {
        let mut window = None;
        let mode = match shot {
            Shot::Area => vec![OsString::from("--select")],
            Shot::PickArea => vec![OsString::from("--pick")],
            Shot::Screen => Vec::new(),
            Shot::Window => {
                let Some(area) = focused_area(&self.scene()) else {
                    return Ok(());
                };
                // The picture is of the screen with the keyboard, counted from its corner.
                let (Some(screen), Some(output)) = (self.screen_area(), self.current_output())
                else {
                    return Ok(());
                };
                // Cut here: the file that the program reads holds the window and nothing else of
                // the screen (audit of 2026-12-30, S-12). Selecting a part needs the whole screen
                // to be shown, so `Area` and `PickArea` still hand it over whole.
                let numbers = in_pixels(area, screen, percent_of(output));
                let Some(part) = cut(width, height, pixels, numbers) else {
                    return Ok(());
                };
                window = Some(part);
                Vec::new()
            }
        };
        let folder = env::var_os("XDG_RUNTIME_DIR").ok_or(io::ErrorKind::NotFound)?;
        let file = match &window {
            Some((width, height, part)) => write_picture(Path::new(&folder), *width, *height, part),
            None => write_picture(Path::new(&folder), width, height, pixels),
        }?;
        let program = env::var_os("SYSDECK_WM_SHOT").unwrap_or_else(|| OsString::from(PROGRAM));
        let mut arguments = vec![file.into_os_string()];
        arguments.extend(mode);
        self.start_session_program(&program, &arguments, ClientState::shot())?;
        Ok(())
    }
}

/// Where an area is in the picture of its screen: left, top, width and height in pixels.
fn in_pixels(area: Rect, screen: Rect, percent: u16) -> [u32; 4] {
    let from = |at: i32, start: i32| u32::try_from(at.saturating_sub(start)).unwrap_or(0);
    let scaled = |length: u32| length.saturating_mul(u32::from(percent)) / 100;
    [
        from(area.x, screen.x),
        from(area.y, screen.y),
        area.width,
        area.height,
    ]
    .map(scaled)
}

/// The focused window and its title bar together.
fn focused_area(scene: &Scene) -> Option<Rect> {
    let window = scene.windows.iter().find(|placed| placed.focused)?;
    let title = scene
        .titles
        .iter()
        .find(|title| title.window == window.window);
    let area = window.area;
    let Some(title) = title.map(|title| title.area) else {
        return Some(area);
    };
    let x = area.x.min(title.x);
    let y = area.y.min(title.y);
    let right = edge(area.x, area.width).max(edge(title.x, title.width));
    let bottom = edge(area.y, area.height).max(edge(title.y, title.height));
    Some(Rect {
        x,
        y,
        width: u32::try_from(right.saturating_sub(x)).ok()?,
        height: u32::try_from(bottom.saturating_sub(y)).ok()?,
    })
}

fn edge(start: i32, length: u32) -> i32 {
    start.saturating_add(i32::try_from(length).unwrap_or(i32::MAX))
}

/// The width, the height and the pixels, in a new file of the user alone.
fn write_picture(folder: &Path, width: u32, height: u32, pixels: &[u8]) -> io::Result<PathBuf> {
    let path = folder.join("sysdeck-shot.raw");
    // One left behind by a program that stopped is replaced, never written over.
    let _ = fs::remove_file(&path);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(&width.to_le_bytes())?;
    file.write_all(&height.to_le_bytes())?;
    file.write_all(pixels)?;
    Ok(path)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use sysdeck_wm_tree::{Placement, Title, WindowId};

    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn placed(window: u64, area: Rect, focused: bool) -> Placement {
        Placement {
            window: WindowId(window),
            area,
            focused,
            floating: false,
            fullscreen: false,
        }
    }

    #[test]
    fn a_window_is_taken_with_its_title() {
        let mut scene = Scene {
            windows: vec![
                placed(1, rect(0, 22, 100, 200), false),
                placed(2, rect(100, 46, 80, 150), true),
            ],
            titles: vec![Title {
                window: WindowId(2),
                area: rect(100, 24, 80, 22),
                focused: true,
                chosen: true,
                floating: false,
            }],
        };
        assert_eq!(focused_area(&scene), Some(rect(100, 24, 80, 172)));
        scene.titles.clear();
        assert_eq!(focused_area(&scene), Some(rect(100, 46, 80, 150)));
        scene.windows.retain(|p| !p.focused);
        assert_eq!(focused_area(&scene), None);
    }

    #[test]
    fn the_crop_is_counted_in_pixels_from_the_corner_of_its_screen() {
        let screen = rect(1000, 0, 800, 600);
        let area = rect(1010, 20, 100, 50);
        assert_eq!(in_pixels(area, screen, 100), [10, 20, 100, 50]);
        assert_eq!(in_pixels(area, screen, 150), [15, 30, 150, 75]);
        assert_eq!(in_pixels(rect(990, 0, 10, 10), screen, 200), [0, 0, 20, 20]);
    }

    #[test]
    fn a_shot_is_taken_out_and_given_when_the_policy_lets_the_screen_be_seen() {
        let (mut state, _display) = crate::record::tests::compositor();
        for shot in [Shot::Area, Shot::Screen, Shot::Window, Shot::PickArea] {
            state.shot = Some(shot);
            state.pending_area = Some(vec![OsString::from("--sound")]);
            assert_eq!(state.allowed_shot(Policy::default()), Some(shot));
            assert_eq!(state.shot, None);
            assert!(state.pending_area.is_some());
        }
        assert_eq!(state.allowed_shot(Policy::default()), None);
    }

    #[test]
    fn with_screen_capture_off_no_shot_is_given_and_no_part_waits_to_be_recorded() {
        let (mut state, _display) = crate::record::tests::compositor();
        let off = Policy {
            screen_capture: false,
            ..Policy::default()
        };
        for shot in [Shot::Area, Shot::Screen, Shot::Window] {
            state.shot = Some(shot);
            state.pending_area = Some(vec![OsString::from("--sound")]);
            assert_eq!(state.allowed_shot(off), None);
            assert_eq!(state.shot, None);
            // A screenshot forgets nothing of a recording.
            assert!(state.pending_area.is_some());
        }
        state.shot = Some(Shot::PickArea);
        assert_eq!(state.allowed_shot(off), None);
        assert_eq!(state.shot, None);
        assert!(state.pending_area.is_none());
        // The strictest policy, the one of a file that cannot be trusted, says the same.
        state.shot = Some(Shot::Screen);
        assert_eq!(state.allowed_shot(Policy::STRICT), None);
    }

    #[test]
    fn the_picture_is_written_for_the_user_alone_and_replaced() {
        let name = format!("sysdeck-wm-shot-{}", std::process::id());
        let folder = env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();

        write_picture(&folder, 9, 9, &[0; 4]).unwrap();
        let file = write_picture(&folder, 1, 2, &[7; 8]).unwrap();

        assert_eq!(
            fs::read(&file).unwrap(),
            [1, 0, 0, 0, 2, 0, 0, 0, 7, 7, 7, 7, 7, 7, 7, 7]
        );
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        fs::remove_dir_all(folder).unwrap();
    }
}
