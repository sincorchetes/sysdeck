//! Drawing the Users panel: the people and the groups in a list, and what the one under the
//! cursor is, below.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use rust_i18n::t;
use sysdeck_core::{
    group_file::{GID_MIN, changeable, is_powerful},
    system_settings::utc_text,
};
use sysdeck_panel::palette;

use crate::{
    accounts::Trouble,
    model::{Group, Snapshot, User, clean},
    panel::{Row, UsersPanel},
};

/// The width of the name column.
const NAME: usize = 24;
/// Rows the detail may take, borders included.
const DETAIL_ROWS: u16 = 12;

pub fn draw(panel: &mut UsersPanel, frame: &mut Frame, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(palette::muted()))
        .title(format!(" {} ", t!("title")));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [list, detail, foot] = Layout::vertical([
        Constraint::Min(4),
        Constraint::Length(DETAIL_ROWS),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(footer(panel)), foot);
    if let Some(trouble) = &panel.trouble {
        let text = Line::styled(trouble_text(trouble), Style::new().fg(palette::muted()));
        return frame.render_widget(Paragraph::new(text), list);
    }
    let Some(snapshot) = &panel.snapshot else {
        let text = Line::styled(
            t!("loading").into_owned(),
            Style::new().fg(palette::muted()),
        );
        return frame.render_widget(Paragraph::new(text), list);
    };
    let (lines, at, row_lines) = lines(panel, snapshot);
    panel.scroll.reveal(at, usize::from(list.height));
    let cursor = panel.cursor();
    panel
        .scroll
        .show_rows(frame, list, lines, &row_lines, cursor);
    if let Some(row) = panel.current() {
        let block = Block::default()
            .borders(Borders::TOP)
            .border_style(Style::new().fg(palette::muted()));
        let inner = block.inner(detail);
        frame.render_widget(block, detail);
        frame.render_widget(Paragraph::new(describe(snapshot, row)), inner);
    }
}

fn footer(panel: &UsersPanel) -> Line<'static> {
    match &panel.notice {
        Some((text, ok)) => {
            let color = if *ok { palette::good() } else { palette::bad() };
            Line::styled(clean(text), Style::new().fg(color))
        }
        None => Line::styled(
            t!("keys_line").into_owned(),
            Style::new().fg(palette::muted()),
        ),
    }
}

/// The lines of the list, the line of the cursor and the line each row is on.
fn lines(panel: &UsersPanel, snapshot: &Snapshot) -> (Vec<Line<'static>>, usize, Vec<usize>) {
    let (rows, cursor) = (panel.rows(), panel.cursor());
    let mut lines = vec![section("people", snapshot.users.len())];
    let mut at = 0;
    let mut row_lines = vec![];
    for (n, row) in rows.iter().enumerate() {
        if matches!(row, Row::Group(_)) && n == snapshot.users.len() {
            lines.push(Line::default());
            lines.push(section("groups", snapshot.groups.len()));
        }
        if n == cursor {
            at = lines.len();
        }
        let line = match row {
            Row::User(user) => user_line(user, user.uid == snapshot.me),
            Row::Group(group) => group_line(group),
        };
        row_lines.push(lines.len());
        lines.push(if n == cursor {
            line.style(Style::new().add_modifier(Modifier::REVERSED))
        } else {
            line
        });
    }
    (lines, at, row_lines)
}

fn section(name: &'static str, count: usize) -> Line<'static> {
    Line::styled(
        format!(" {} ({count})", t!(name)),
        Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD),
    )
}

fn pad(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    out.extend(std::iter::repeat_n(
        ' ',
        width.saturating_sub(out.chars().count()),
    ));
    out
}

fn user_line(user: &User, me: bool) -> Line<'static> {
    let mut spans = vec![
        Span::styled(
            format!("   {}", pad(&user.name, NAME)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            format!("{:>6}  ", user.uid),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(user.full_name.clone(), Style::new().fg(palette::text())),
    ];
    for (on, key, color) in [
        (user.admin, "admin", palette::warn()),
        (user.locked, "locked", palette::bad()),
        (me, "you", palette::good()),
    ] {
        if on {
            spans.push(Span::styled(
                format!("  [{}]", t!(key)),
                Style::new().fg(color),
            ));
        }
    }
    Line::from(spans)
}

fn group_line(group: &Group) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            format!("   {}", pad(&group.name, NAME)),
            Style::new().fg(palette::text()),
        ),
        Span::styled(
            format!("{:>6}  ", group.gid),
            Style::new().fg(palette::muted()),
        ),
        Span::styled(group.members.join(", "), Style::new().fg(palette::muted())),
    ])
}

fn describe(snapshot: &Snapshot, row: Row<'_>) -> Vec<Line<'static>> {
    let field = |key: &str, value: String| {
        Line::from(vec![
            Span::styled(
                format!(" {:<14}", t!(key)),
                Style::new().fg(palette::muted()),
            ),
            Span::styled(clean(&value), Style::new().fg(palette::text())),
        ])
    };
    match row {
        Row::User(user) => {
            let kind = if user.admin { "admin" } else { "standard" };
            let last = user
                .last_login
                .and_then(|s| u64::try_from(s).ok())
                .map_or_else(|| t!("never").into_owned(), |s| utc_text(s * 1_000_000));
            let groups: Vec<_> = snapshot
                .groups_of(user)
                .iter()
                .map(|g| g.name.clone())
                .collect();
            vec![
                field("f_name", format!("{} ({})", user.name, user.uid)),
                field("f_full_name", user.full_name.clone()),
                field("f_type", t!(kind).into_owned()),
                field("f_home", user.home.clone()),
                field("f_shell", user.shell.clone()),
                field("f_last_login", last),
                field("f_groups", groups.join(", ")),
            ]
        }
        Row::Group(group) => {
            let main: Vec<_> = snapshot
                .primary_of(group)
                .iter()
                .map(|u| u.name.clone())
                .collect();
            let manage = if group.gid >= GID_MIN && !is_powerful(&group.name) {
                "manage_custom"
            } else if changeable(&group.name, group.gid) {
                "manage_members"
            } else {
                "manage_locked"
            };
            vec![
                field("f_name", format!("{} ({})", group.name, group.gid)),
                field("f_members", group.members.join(", ")),
                field("f_main_of", main.join(", ")),
                field("f_manage", t!(manage).into_owned()),
            ]
        }
    }
}

pub(crate) fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoService => t!("no_service").into_owned(),
        Trouble::NoGroupService => t!("no_group_service").into_owned(),
        Trouble::NotGranted => t!(
            "not_granted",
            command = sysdeck_core::grant::GROUPS.command()
        )
        .into_owned(),
        Trouble::Other(error) => t!("failed", error = clean(error)).into_owned(),
    }
}
