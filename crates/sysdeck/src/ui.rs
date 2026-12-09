//! Draws the shell: the sidebar, the block around the work area, the help line and the clock.
//! What goes inside the block is drawn by the selected panel.

use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::{Focus, PanelView, click, draw_hints, hints, palette};

use crate::{app::App, calendar_draw, help_draw, hits::Hits, icons, nix_draw, prompt_draw};

/// Columns of the module list with the names, and with only the icons.
const SIDEBAR_WIDTH: u16 = 21;
const FOLDED_WIDTH: u16 = 5;

/// The most rows the help line may take when its hints do not fit on one.
const MAX_HELP_ROWS: u16 = 3;

/// The screen with `clock` on its last row, as a terminal multiplexer shows it.
pub fn draw(frame: &mut Frame, app: &mut App, clock: &str) {
    click::clear();
    frame.render_widget(
        Block::default().style(Style::new().bg(palette::base()).fg(palette::text())),
        frame.area(),
    );

    let [screen, status] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(frame.area());
    if app.is_bare() {
        *app.hits_mut() = Hits::default();
        draw_panel_alone(frame, screen, app);
    } else {
        draw_dashboard(frame, screen, app);
    }
    app.hits_mut().clock = draw_clock(frame, status, clock);
    draw_overlays(frame, app);
    app.hits_mut().regions = click::take();
}

/// Draws the clock at the right of `area`, and returns where it is: it opens the calendar.
fn draw_clock(frame: &mut Frame, area: Rect, clock: &str) -> Rect {
    let text = format!("{clock} ");
    let line = Paragraph::new(text.as_str())
        .alignment(Alignment::Right)
        .style(Style::new().bg(palette::surface()).fg(palette::text()));
    frame.render_widget(line, area);
    let width = u16::try_from(text.chars().count())
        .unwrap_or(u16::MAX)
        .min(area.width);
    Rect {
        x: area.right() - width,
        width,
        ..area
    }
}

/// The selected panel with no list, border or help line.
fn draw_panel_alone(frame: &mut Frame, area: Rect, app: &mut App) {
    if let Some(panel) = app.selected_panel_mut() {
        panel.draw(frame, area);
    }
}

fn draw_dashboard(frame: &mut Frame, area: Rect, app: &mut App) {
    let sidebar_width = if app.is_folded() {
        FOLDED_WIDTH
    } else {
        SIDEBAR_WIDTH
    };
    let work_focused = app.focus() == Focus::Work;
    let hints = hints::parse(&help_text(app, work_focused));
    let max_rows = (area.height / 6).clamp(1, MAX_HELP_ROWS);
    let (rows, more) = hints::flow(&hints, area.width, max_rows);
    let [main, footer] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(rows.len() as u16)]).areas(area);
    let [side, work] =
        Layout::horizontal([Constraint::Length(sidebar_width), Constraint::Min(0)]).areas(main);

    let offset = draw_sidebar(frame, side, app, !work_focused);
    draw_work_area(frame, work, app, work_focused);
    draw_hints(frame, footer, &hints, &rows, more);
    *app.hits_mut() = Hits {
        regions: vec![],
        sidebar: side,
        sidebar_offset: offset,
        work,
        ..Hits::default()
    };
}

/// The help line of whatever has the focus.
fn help_text(app: &App, work_focused: bool) -> String {
    match app.panels().get(app.selected()) {
        Some(panel) if work_focused => panel.help().into_owned(),
        _ => t!("help_sidebar").into_owned(),
    }
}

/// What goes over the screen: the help, the NixOS lines and the password prompt.
fn draw_overlays(frame: &mut Frame, app: &mut App) {
    if app.help_modal_mut().is_open() {
        let (title, groups) = app.help_content();
        help_draw::draw(frame, &title, &groups, app.help_modal_mut());
    }
    if app.nix_modal_mut().1.is_open() {
        let (title, modal) = app.nix_modal_mut();
        nix_draw::draw(frame, &title, modal);
    }
    if let Some(rect) = calendar_draw::draw(frame, app.calendar()) {
        app.hits_mut().calendar = rect;
    }
    prompt_draw::draw(frame, app.prompt());
}

/// Draws the module list and says how many of its first rows are scrolled out of view.
fn draw_sidebar(frame: &mut Frame, area: Rect, app: &App, focused: bool) -> usize {
    let items: Vec<ListItem> = app
        .panels()
        .iter()
        .map(|p| ListItem::new(row(p.as_ref(), app.is_folded())))
        .collect();
    let selected = (!items.is_empty()).then_some(app.selected());
    let mut state = ListState::default().with_selected(selected);
    let list = List::new(items)
        .block(panel_block(sidebar_title(app.is_folded()), focused))
        .highlight_style(
            Style::new()
                .bg(palette::surface())
                .fg(palette::accent())
                .add_modifier(Modifier::BOLD),
        );
    frame.render_stateful_widget(list, area, &mut state);
    state.offset()
}

/// A row of the module list: the icon and the name, or only the icon when folded.
fn row(panel: &dyn PanelView, folded: bool) -> String {
    if folded {
        format!(" {} ", icons::icon(panel))
    } else {
        format!(" {}  {}", icons::icon(panel), panel.title())
    }
}

/// The title of the module list, which has no room for it when folded.
fn sidebar_title(folded: bool) -> String {
    if folded {
        String::new()
    } else {
        "sysdeck".to_owned()
    }
}
/// The right-hand block, titled with the selected panel, with the panel inside.
fn draw_work_area(frame: &mut Frame, area: ratatui::layout::Rect, app: &mut App, focused: bool) {
    let title = app
        .panels()
        .get(app.selected())
        .map(|p| p.title().into_owned())
        .unwrap_or_default();
    let block = panel_block(title, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if let Some(panel) = app.selected_panel_mut() {
        panel.draw(frame, inner);
    }
}

/// A rounded block; the one that has the focus gets the accent color.
fn panel_block(title: String, focused: bool) -> Block<'static> {
    let border: Color = if focused {
        palette::accent()
    } else {
        palette::muted()
    };
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(border))
        .title(title)
}

#[cfg(test)]
mod tests;
