//! Drawing the booleans of the SELinux policy: the list, and what the one under the cursor means.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use rust_i18n::t;
use sysdeck_core::security::mac::Boolean;
use sysdeck_panel::palette;

use crate::{
    draw::{framed, muted},
    panel::AccessControlPanel,
};

pub fn draw(panel: &mut AccessControlPanel, frame: &mut Frame, list: Rect, detail: Rect) {
    let shown = panel.booleans_shown();
    if shown.is_empty() {
        let text = if panel.booleans.filter.is_empty() {
            t!("booleans_none")
        } else {
            t!("booleans_none_filtered", filter = panel.booleans.filter)
        };
        return frame.render_widget(Paragraph::new(muted(&text)), list);
    }
    let title = if panel.booleans.filter.is_empty() {
        t!("booleans_title", count = shown.len())
    } else {
        t!(
            "booleans_title_filtered",
            count = shown.len(),
            filter = panel.booleans.filter
        )
    };
    let block = framed(title.into_owned());
    let inner = block.inner(list);
    frame.render_widget(block, list);
    let cursor = panel.booleans.cursor.min(shown.len() - 1);
    let lines = shown
        .iter()
        .enumerate()
        .map(|(at, boolean)| row(boolean, at == cursor))
        .collect();
    let chosen = shown[cursor].clone();
    panel
        .booleans
        .scroll
        .reveal(cursor, usize::from(inner.height));
    panel.booleans.scroll.show_list(frame, inner, lines, cursor);
    draw_detail(frame, detail, &chosen);
}

fn row(boolean: &Boolean, selected: bool) -> Line<'static> {
    let base = if selected {
        Style::new().add_modifier(Modifier::REVERSED)
    } else {
        Style::new()
    };
    let (word, color) = if boolean.on {
        (t!("on"), palette::good())
    } else {
        (t!("off"), palette::muted())
    };
    let mut spans = vec![
        Span::styled(format!(" {word:<5}"), base.fg(color)),
        Span::styled(boolean.name.clone(), base.fg(palette::text())),
    ];
    if boolean.on != boolean.pending {
        spans.push(Span::styled(
            format!("  {}", t!("waiting")),
            base.fg(palette::warn()),
        ));
    }
    Line::from(spans)
}

fn draw_detail(frame: &mut Frame, area: Rect, boolean: &Boolean) {
    let block = framed(boolean.name.clone());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let note = if boolean.on != boolean.pending {
        t!("boolean_waiting")
    } else if boolean.on {
        t!("boolean_on")
    } else {
        t!("boolean_off")
    };
    frame.render_widget(
        Paragraph::new(vec![muted(&note), muted(&t!("boolean_until_boot"))]),
        inner,
    );
}
