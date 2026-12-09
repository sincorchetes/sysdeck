use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::fake::fake;

const CLOCK: &str = "2026-12-09 14:05 CET";

fn three() -> App {
    App::with_panels(vec![fake("a").0, fake("b").0, fake("c").0])
}

fn render(app: &mut App) -> String {
    render_sized(app, 60, 12)
}

fn render_sized(app: &mut App, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, app, CLOCK)).unwrap();
    term.backend().to_string()
}

#[test]
fn the_sidebar_lists_every_panel_with_its_icon() {
    let out = render(&mut three());
    for title in ["*  a", "*  b", "*  c"] {
        assert!(out.contains(title), "missing {title:?} in\n{out}");
    }
}

#[test]
fn only_the_selected_row_is_highlighted() {
    let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
    term.draw(|f| draw(f, &mut three(), CLOCK)).unwrap();
    let buf = term.backend().buffer();
    // Items start below the top border; x=3 is inside the sidebar.
    assert_eq!(buf[(3, 1)].bg, palette::surface());
    assert_eq!(buf[(3, 2)].bg, palette::base());
}

#[test]
fn the_highlight_follows_the_selection() {
    let mut app = three();
    app.handle_key(KeyCode::Down);
    let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
    term.draw(|f| draw(f, &mut app, CLOCK)).unwrap();
    let buf = term.backend().buffer();
    assert_eq!(buf[(3, 1)].bg, palette::base());
    assert_eq!(buf[(3, 2)].bg, palette::surface());
}

#[test]
fn the_work_area_is_titled_and_filled_by_the_selected_panel() {
    let mut app = three();
    app.handle_key(KeyCode::Down); // b
    let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
    term.draw(|f| draw(f, &mut app, CLOCK)).unwrap();
    let out = term.backend().to_string();
    assert!(out.contains("panel b") && !out.contains("panel a"), "{out}");
    // The block's title is on the border row, the panel starts inside the block.
    let buf = term.backend().buffer();
    assert_eq!(buf[(22, 0)].symbol(), "b");
    assert_eq!(buf[(22, 1)].symbol(), "p");
}

#[test]
fn blocks_have_rounded_borders() {
    assert!(render(&mut three()).contains('╭'));
}

#[test]
fn the_focused_block_gets_the_accent_border() {
    let mut app = three();
    let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
    term.draw(|f| draw(f, &mut app, CLOCK)).unwrap();
    // (0, 0) is the sidebar's corner and (21, 0) the work area's.
    assert_eq!(term.backend().buffer()[(0, 0)].fg, palette::accent());
    assert_eq!(term.backend().buffer()[(21, 0)].fg, palette::muted());

    app.handle_key(KeyCode::Enter);
    term.draw(|f| draw(f, &mut app, CLOCK)).unwrap();
    assert_eq!(term.backend().buffer()[(0, 0)].fg, palette::muted());
    assert_eq!(term.backend().buffer()[(21, 0)].fg, palette::accent());
}

#[test]
fn the_help_line_follows_the_focus() {
    let mut app = three();
    let sidebar = render_sized(&mut app, 100, 12);
    assert!(sidebar.contains("Enter/l: open"), "{sidebar}");
    assert!(!sidebar.contains("fake help"), "{sidebar}");

    app.handle_key(KeyCode::Enter);
    let work = render_sized(&mut app, 100, 12);
    assert!(work.contains("fake help"), "{work}");
    assert!(!work.contains("Enter/l: open"), "{work}");
}

#[test]
fn without_panels_only_the_frame_and_the_sidebar_help_are_drawn() {
    let mut app = App::with_panels(vec![]);
    let out = render_sized(&mut app, 100, 12);
    assert!(
        out.contains("sysdeck") && out.contains("Enter/l: open"),
        "{out}"
    );
}

#[test]
fn the_catalogs_have_the_same_keys() {
    sysdeck_testutil::assert_same_keys(
        include_str!("../../locales/en-US.yml"),
        include_str!("../../locales/es-ES.yml"),
    );
}

#[test]
fn the_help_modal_is_drawn_over_the_screen_and_the_line_at_the_bottom_stays() {
    let mut app = three();
    app.handle_key(KeyCode::Enter); // the work area, so its help line is the one shown
    app.handle_key(KeyCode::Char('?'));

    let out = render_sized(&mut app, 100, 24);

    assert!(out.contains("Help · a"), "{out}");
    assert!(
        out.contains("keys of a") && out.contains("does x in a"),
        "{out}"
    );
    assert!(out.contains("Everywhere"), "{out}");
    assert!(out.contains("Esc/?: close"), "{out}");
    assert!(
        out.contains("fake help"),
        "the line at the bottom is still there: {out}"
    );
}

#[test]
fn closed_it_is_not_there() {
    let mut app = three();

    let out = render_sized(&mut app, 100, 24);

    assert!(!out.contains("Help ·"), "{out}");
}

#[test]
fn the_sidebar_line_tells_where_the_help_is() {
    let out = render_sized(&mut three(), 100, 12);

    assert!(out.contains("?: help"), "{out}");
}

#[test]
fn a_folded_sidebar_shows_only_the_icons_and_leaves_the_room_to_the_work_area() {
    let mut app = three();
    app.toggle_fold();
    let out = render(&mut app);
    assert!(!out.contains("sysdeck") && !out.contains("*  a"), "{out}");
    assert_eq!(out.matches('*').count(), 3, "{out}");
    let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
    term.draw(|f| draw(f, &mut app, CLOCK)).unwrap();
    let buf = term.backend().buffer();
    assert_eq!(
        buf[(5, 0)].symbol(),
        "\u{256d}",
        "the work area starts after 5 columns"
    );
    assert_eq!(
        buf[(6, 0)].symbol(),
        "a",
        "and it is still titled by the panel"
    );
}

#[test]
fn the_highlight_still_follows_the_selection_when_folded() {
    let mut app = three();
    app.toggle_fold();
    app.handle_key(KeyCode::Down);
    let mut term = Terminal::new(TestBackend::new(60, 12)).unwrap();
    term.draw(|f| draw(f, &mut app, CLOCK)).unwrap();
    let buf = term.backend().buffer();
    assert_eq!(buf[(2, 1)].bg, palette::base());
    assert_eq!(buf[(2, 2)].bg, palette::surface());
}

#[test]
fn the_last_row_says_the_date_and_time_with_the_module_list_or_without_it() {
    let mut app = three();
    for bare in [false, true] {
        if bare {
            app.start_as_terminal();
        }
        let out = render(&mut app);
        let last = out.lines().last().unwrap();
        assert!(last.contains(CLOCK), "bare {bare}: {out}");
    }
}
