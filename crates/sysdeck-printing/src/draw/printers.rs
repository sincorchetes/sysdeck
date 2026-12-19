//! The printers: name, state, whether they take jobs, where they are and how they connect.

use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};
use rust_i18n::t;
use sysdeck_ipp::{Printer, PrinterState};
use sysdeck_panel::palette;

use super::{muted, row};
use crate::backend::Failure;
use crate::{
    panel::{PrintingPanel, Section},
    text::{clean, fit},
};

const NAME_WIDTH: usize = 24;
const STATE_WIDTH: usize = 11;
const ACCEPT_WIDTH: usize = 18;
const REST: usize = 160;

pub fn draw(panel: &mut PrintingPanel, frame: &mut Frame, area: Rect) {
    if matches!(panel.printers, Some(Err(Failure::ServiceMissing))) {
        let text = t!("view_service_missing").into_owned();
        frame.render_widget(ratatui::widgets::Paragraph::new(muted(text)), area);
        return;
    }
    if panel.printer_list().is_empty() {
        frame.render_widget(
            ratatui::widgets::Paragraph::new(muted(t!("no_printers").into_owned())),
            area,
        );
        return;
    }
    let default = match &panel.printers {
        Some(Ok(printers)) => printers.default.clone(),
        _ => None,
    };
    let focused = panel.section == Section::Printers;
    let lines: Vec<_> = panel
        .printer_list()
        .iter()
        .enumerate()
        .map(|(place, printer)| {
            let is_default = default.as_ref() == Some(&printer.name);
            row(
                line(printer, is_default),
                focused && place == panel.printer_cursor,
            )
        })
        .collect();
    panel
        .printer_scroll
        .reveal(panel.printer_cursor, usize::from(area.height));
    panel.printer_scroll.show(frame, area, lines);
}

fn line(printer: &Printer, is_default: bool) -> Line<'static> {
    let (state, color) = state(printer.state);
    let (accepting, accepting_color) = if printer.accepting_jobs {
        (t!("accepting"), palette::good())
    } else {
        (t!("rejecting"), palette::warn())
    };
    let mark = if is_default { "*" } else { " " };
    let name = if is_default {
        format!("{} [{}]", printer.name, t!("default_mark"))
    } else {
        printer.name.to_string()
    };
    Line::from(vec![
        Span::styled(format!(" {mark} "), Style::new().fg(palette::accent())),
        Span::styled(
            fit(&name, NAME_WIDTH + 12),
            Style::new().fg(palette::text()),
        ),
        Span::styled(fit(&state, STATE_WIDTH), Style::new().fg(color)),
        Span::styled(
            fit(&accepting, ACCEPT_WIDTH),
            Style::new().fg(accepting_color),
        ),
        Span::styled(
            clean(&details(printer), REST),
            Style::new().fg(palette::muted()),
        ),
    ])
}

fn state(state: PrinterState) -> (String, ratatui::style::Color) {
    match state {
        PrinterState::Idle => (t!("printer_idle").into_owned(), palette::good()),
        PrinterState::Processing => (t!("printer_processing").into_owned(), palette::accent()),
        PrinterState::Stopped => (t!("printer_stopped").into_owned(), palette::bad()),
        PrinterState::Unknown(_) => (t!("printer_unknown").into_owned(), palette::muted()),
    }
}

/// Where it is, what it is and how it connects. The device URI has no credentials: `Uri` took
/// them out when it was made.
fn details(printer: &Printer) -> String {
    let place = if printer.location.is_empty() {
        t!("no_location").into_owned()
    } else {
        printer.location.to_string()
    };
    let mut parts = vec![place, printer.make_and_model.to_string()];
    if let Some(uri) = &printer.device_uri {
        parts.push(uri.to_string());
    }
    parts.retain(|part| !part.is_empty());
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use sysdeck_ipp::Uri;

    use super::*;
    use crate::fixtures::printer;

    #[test]
    fn the_details_join_place_model_and_uri_without_empty_parts() {
        rust_i18n::set_locale("en-US");
        let mut made = printer("hp");
        assert_eq!(details(&made), "Office · Acme LaserJet");
        made.location = sysdeck_ipp::SafeText::default();
        made.make_and_model = sysdeck_ipp::SafeText::default();
        assert_eq!(details(&made), "no location");
        made.device_uri = Some(Uri::new("ipps://alice:secret@printer.lan/ipp/print").unwrap());
        let shown = details(&made);
        assert!(shown.ends_with("printer.lan/ipp/print"), "{shown}");
        assert!(
            !shown.contains("secret") && !shown.contains("alice"),
            "{shown}"
        );
    }
}
