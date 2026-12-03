//! The box for sending files: the way, the device, and how far it has gone.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Paragraph},
};
use rust_i18n::t;
use sysdeck_panel::Backdrop;
use sysdeck_panel::{Load, palette};

use super::sanitize;
use crate::{
    panel::{
        Dialog,
        send::{Stage, trouble_text},
    },
    send::Step,
};

const WIDTH: u16 = 66;
const HEIGHT: u16 = 14;
/// Width of the bar of progress, in cells.
const BAR: usize = 30;

pub(crate) fn send(dialog: &Dialog, frame: &mut Frame, area: Rect) {
    if let Stage::Mail(form) = &dialog.stage {
        form.draw(frame, area);
        return;
    }
    let width = WIDTH.min(area.width);
    let height = HEIGHT.min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered()
        .title(format!(" {} ", t!("send_title")))
        .border_style(Style::new().fg(palette::accent()));
    let rows = usize::from(height.saturating_sub(6)).max(1);
    frame.render_widget(Backdrop, rect);
    frame.render_widget(Paragraph::new(lines(dialog, rows)).block(block), rect);
}

fn lines(dialog: &Dialog, rows: usize) -> Vec<Line<'static>> {
    let what = match dialog.names.as_slice() {
        [name] => t!("send_files_one", name = sanitize(name)),
        names => t!("send_files_many", count = names.len()),
    };
    let mut lines = vec![plain(&what), Line::raw("")];
    let hint = match &dialog.stage {
        Stage::Way(cursor) => {
            lines.push(choice(&t!("send_way_bluetooth"), *cursor == 0));
            lines.push(choice(&t!("send_way_email"), *cursor == 1));
            "send_choose_hint"
        }
        Stage::Composing => {
            lines.push(muted(&t!("mail_opening")));
            "send_wait_hint"
        }
        Stage::Mail(_) => "send_wait_hint",
        Stage::Devices { list, cursor } => {
            lines.extend(devices(list, *cursor, rows));
            "send_choose_hint"
        }
        Stage::Sending { peer, step, cancel } => {
            lines.push(plain(&t!("send_to", name = sanitize(&peer.name))));
            lines.extend(progress(step.as_ref(), cancel.is_cancelled()));
            "send_cancel_hint"
        }
    };
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        format!(" {}", t!(hint)),
        Style::new().fg(palette::muted()),
    ));
    lines
}

fn devices(
    list: &Load<Vec<crate::send::Peer>, crate::send::Trouble>,
    cursor: usize,
    rows: usize,
) -> Vec<Line<'static>> {
    match list {
        Load::Idle | Load::Loading => vec![muted(&t!("send_looking"))],
        Load::Failed(trouble) => vec![Line::styled(
            format!(" {}", sanitize(&trouble_text(trouble))),
            Style::new().fg(palette::bad()),
        )],
        Load::Ready(peers) if peers.is_empty() => vec![muted(&t!("send_no_devices"))],
        Load::Ready(peers) => {
            let start = (cursor + 1).saturating_sub(rows);
            peers
                .iter()
                .enumerate()
                .skip(start)
                .take(rows)
                .map(|(at, peer)| {
                    choice(
                        &format!("{}  {}", sanitize(&peer.name), peer.address),
                        at == cursor,
                    )
                })
                .collect()
        }
    }
}

fn progress(step: Option<&Step>, cancelling: bool) -> Vec<Line<'static>> {
    let Some(step) = step else {
        return vec![muted(&t!("send_waiting"))];
    };
    let place = t!(
        "send_progress",
        number = step.number,
        total = step.total,
        file = sanitize(&step.file)
    );
    let percent = step
        .sent
        .min(step.size)
        .saturating_mul(100)
        .checked_div(step.size)
        .map_or(0, |p| usize::try_from(p).unwrap_or(100));
    let filled = percent * BAR / 100;
    let bar = format!(
        " [{}{}] {percent} %",
        "#".repeat(filled),
        " ".repeat(BAR - filled)
    );
    let mut lines = vec![
        plain(&place),
        Line::styled(bar, Style::new().fg(palette::accent())),
    ];
    if cancelling {
        lines.push(muted(&t!("send_cancelling")));
    }
    lines
}

fn plain(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::text()))
}

fn muted(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Style::new().fg(palette::muted()))
}

fn choice(text: &str, selected: bool) -> Line<'static> {
    let style = if selected {
        Style::new()
            .bg(palette::surface())
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(palette::text())
    };
    Line::styled(format!("  {text}"), style)
}
