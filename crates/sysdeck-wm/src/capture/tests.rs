#![allow(clippy::unwrap_used)]

use sysdeck_compositor::backend::drm::DrmNode;
use sysdeck_compositor::output::{Mode, Output, PhysicalProperties, Subpixel};
use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;

use super::*;
use crate::app::App;
use crate::sync::ExplicitSync;
use sysdeck_compositor::wayland::image_capture_source::ToplevelCaptureSourceHandler;
use sysdeck_monitors::Folders;
use sysdeck_wm_tree::WindowId;

fn compositor() -> State {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let display: Display<State> = Display::new().unwrap();
    let sync = ExplicitSync::new(events.handle());
    State::new(
        &display.handle(),
        events.get_signal(),
        "unused".into(),
        sync,
        events.handle(),
    )
    .unwrap()
}

const LINEAR: Modifier = Modifier::Linear;
const OTHER: Modifier = Modifier::Invalid;

#[test]
fn a_picture_is_made_only_in_the_formats_of_eight_bits() {
    let drawable = [
        (Fourcc::Argb8888, LINEAR),
        (Fourcc::Rgb565, LINEAR),
        (Fourcc::Xrgb2101010, LINEAR),
        (Fourcc::Xbgr8888, LINEAR),
    ];
    let formats = group(drawable);
    let codes: Vec<Fourcc> = formats.iter().map(|(code, _)| *code).collect();
    assert_eq!(codes, [Fourcc::Argb8888, Fourcc::Xbgr8888]);
}

#[test]
fn the_modifiers_of_a_format_are_gathered_in_the_order_they_came() {
    let formats = group([
        (Fourcc::Xrgb8888, LINEAR),
        (Fourcc::Argb8888, OTHER),
        (Fourcc::Xrgb8888, OTHER),
        (Fourcc::Argb8888, LINEAR),
    ]);
    assert_eq!(
        formats,
        vec![
            (Fourcc::Xrgb8888, vec![LINEAR, OTHER]),
            (Fourcc::Argb8888, vec![OTHER, LINEAR]),
        ]
    );
}

#[test]
fn nothing_the_card_can_draw_in_eight_bits_is_nothing() {
    assert!(group([]).is_empty());
    assert!(group([(Fourcc::Rgb565, LINEAR)]).is_empty());
}

#[test]
fn a_frame_is_due_only_for_a_picture_it_has_not_had() {
    assert!(is_due(0, 1));
    assert!(is_due(4, 5));
    assert!(!is_due(5, 5));
    assert!(!is_due(6, 5));
}

#[test]
fn each_drawing_of_the_screen_is_a_picture_more_and_the_first_is_there_from_the_start() {
    let mut state = compositor();
    // A session that has had nothing is behind the first.
    assert!(is_due(0, state.capture.drawn));
    let before = state.capture.drawn;
    state.capture.screen_drawn();
    assert_eq!(state.capture.drawn, before + 1);
    state.capture.drawn = u64::MAX;
    state.capture.screen_drawn();
    assert_eq!(state.capture.drawn, u64::MAX);
}

#[test]
fn nothing_is_told_while_nothing_changed_and_there_is_no_session_at_the_start() {
    let state = compositor();
    assert_eq!(state.capture.open(), 0);
    assert_eq!(state.capture.told, 0);
    assert!(state.capture.waiting.is_empty());
}

#[test]
fn without_a_card_to_draw_on_nothing_is_offered_to_the_programs() {
    let state = compositor();
    assert!(state.capture.dma.is_none());
}

fn screen_of(name: &str, size: (i32, i32)) -> Output {
    let output = Output::new(
        name.to_owned(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: String::new(),
            model: String::new(),
            serial_number: String::new(),
        },
    );
    let mode = Mode {
        size: size.into(),
        refresh: 60_000,
    };
    output.change_current_state(Some(mode), None, None, Some((0, 0).into()));
    output
}

/// A card to draw on: the render node 128 of the kernel.
fn a_card() -> DmabufConstraints {
    DmabufConstraints {
        node: DrmNode::from_dev_id((226 << 8) | 128).unwrap(),
        formats: group([(Fourcc::Xrgb8888, LINEAR)]),
    }
}

#[test]
fn a_screen_is_offered_with_its_size_the_formats_of_the_card_and_no_shared_memory() {
    let mut state = compositor();
    let screen = screen_of("DP-9", (2560, 1440));
    // With no card to draw on there is nothing to offer.
    assert!(offered(&state, &screen).is_none());
    state.capture.dma = Some(a_card());
    let constraints = offered(&state, &screen).unwrap();
    assert_eq!((constraints.size.w, constraints.size.h), (2560, 1440));
    assert!(constraints.shm.is_empty());
    let dma = constraints.dma.unwrap();
    assert_eq!(dma.formats, vec![(Fourcc::Xrgb8888, vec![LINEAR])]);
}

#[test]
fn a_screen_with_no_mode_is_not_offered() {
    let mut state = compositor();
    state.capture.dma = Some(a_card());
    let screen = Output::new(
        "none".to_owned(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: String::new(),
            model: String::new(),
            serial_number: String::new(),
        },
    );
    assert!(offered(&state, &screen).is_none());
}

#[test]
fn a_source_made_of_a_screen_remembers_it_and_is_offered_with_its_size() {
    let mut state = compositor();
    state.capture.dma = Some(a_card());
    let screen = screen_of("DP-9", (1920, 1080));
    let source = ImageCaptureSource::new();
    // A source nobody made of a screen is nothing.
    assert!(output_of(&source).is_none());
    assert!(state.capture_constraints(&source).is_none());
    state.output_source_created(source.clone(), &screen);
    assert_eq!(output_of(&source), Some(screen.clone()));
    let constraints = state.capture_constraints(&source).unwrap();
    assert_eq!((constraints.size.w, constraints.size.h), (1920, 1080));
}

#[test]
fn a_source_of_a_screen_that_is_gone_is_nothing() {
    let source = ImageCaptureSource::new();
    {
        let screen = screen_of("DP-9", (800, 600));
        let mut state = compositor();
        state.output_source_created(source.clone(), &screen);
        assert!(output_of(&source).is_some());
    }
    assert!(output_of(&source).is_none());
}

struct Home(std::path::PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn folders_of(name: &str) -> (Home, Folders) {
    let home =
        std::env::temp_dir().join(format!("sysdeck-capture-wm-{}-{name}", std::process::id()));
    let folders = Folders {
        config: home.join("config"),
        session: home.join("session"),
    };
    (Home(home), folders)
}

#[test]
fn how_many_are_seen_is_said_only_when_it_changed_and_none_takes_the_file_away() {
    let mut state = compositor();
    let (_home, folders) = folders_of("told");
    // Nothing seen and nothing said: nothing is written.
    state.tell_capture_in(&folders);
    assert!(!folders.capture().exists());
    // It was said that two see the screen, and now none does.
    capture::set(&folders, 2).unwrap();
    state.capture.told = 2;
    state.tell_capture_in(&folders);
    assert_eq!(state.capture.told, 0);
    assert!(!folders.capture().exists());
    // What did not change is not said again: a file that is there is left as it is.
    capture::set(&folders, 5).unwrap();
    state.tell_capture_in(&folders);
    assert_eq!(capture::open(&folders), 5);
}

/// What a program is offered for a screen, as when it asks with a source made of it.
fn offered(state: &State, screen: &Output) -> Option<BufferConstraints> {
    let (_, size) = state.subject_pixels(&Subject::Screen(screen.clone()))?;
    state.capture.constraints_of_size(size)
}

#[test]
fn a_window_is_the_pixels_of_its_size_on_the_screen_it_is_on() {
    use super::subject::window_pixels;
    assert_eq!(window_pixels((800, 600), 1.0), Some((800, 600)));
    assert_eq!(window_pixels((800, 600), 2.0), Some((1600, 1200)));
    assert_eq!(window_pixels((801, 601), 1.5), Some((1202, 902)));
    // A window with no size is nothing to see, and one that is huge is held to what can be.
    for none in [(0, 600), (800, 0), (-1, 5), (5, -1)] {
        assert_eq!(window_pixels(none, 1.0), None, "{none:?}");
    }
    assert_eq!(window_pixels((100, 100), 0.0), None);
    assert_eq!(window_pixels((i32::MAX, 10), 1.0), Some((16_384, 10)));
}

#[test]
fn a_source_made_of_a_window_is_that_window_while_it_is_there() {
    use sysdeck_compositor::wayland::foreign_toplevel_list::ForeignToplevelHandle;
    let mut state = compositor();
    let handle: ForeignToplevelHandle = state.toplevels.open(WindowId(3), "t".into(), "a".into());
    let source = ImageCaptureSource::new();
    state.toplevel_source_created(source.clone(), handle);
    assert_eq!(
        subject_of(&state, &source),
        Some(Subject::Window(WindowId(3)))
    );
    // The window is gone: so is what was made of it.
    state.forget_window(WindowId(3));
    assert_eq!(subject_of(&state, &source), None);
    assert!(state.capture_constraints(&source).is_none());
}

#[test]
fn a_window_that_has_no_surface_has_no_pictures() {
    let mut state = compositor();
    state.capture.dma = Some(a_card());
    let handle = state.toplevels.open(WindowId(4), "t".into(), "a".into());
    let source = ImageCaptureSource::new();
    state.toplevel_source_created(source.clone(), handle);
    // There is a handle, but no window of the compositor to draw: nothing is offered.
    assert!(state.capture_constraints(&source).is_none());
    assert!(
        state
            .subject_pixels(&Subject::Window(WindowId(4)))
            .is_none()
    );
}

#[test]
fn the_pointer_is_in_a_window_counted_from_its_corner_only_if_it_is_over_it() {
    use super::subject::pointer_in_window;
    use sysdeck_compositor::utils::{Logical, Point, Size};
    let origin: Point<i32, Logical> = (100, 50).into();
    let size: Size<i32, Logical> = (200, 100).into();
    let at = |x: f64, y: f64| pointer_in_window((x, y).into(), origin, size);
    assert_eq!(at(100.0, 50.0), Some((0.0, 0.0).into()));
    assert_eq!(at(150.5, 120.0), Some((50.5, 70.0).into()));
    assert_eq!(at(299.5, 149.5), Some((199.5, 99.5).into()));
    // The edges that are outside: the one before the corner and the one at the far side.
    assert_eq!(at(99.9, 60.0), None);
    assert_eq!(at(120.0, 49.9), None);
    assert_eq!(at(300.0, 60.0), None);
    assert_eq!(at(120.0, 150.0), None);
}
