//! Drawing of the netplan view.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use rust_i18n::t;
use sysdeck_core::{
    netconf::{Method, format_addresses},
    netplan::Interface,
};
use sysdeck_panel::{ask_box, ask_box_with, palette};

use super::{Modal, NetplanView};

impl NetplanView {
    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        let [head, body, foot] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(2),
        ])
        .areas(area);
        let heading = Style::new()
            .fg(palette::accent())
            .add_modifier(Modifier::BOLD);
        frame.render_widget(Paragraph::new(t!("netplan.title")).style(heading), head);
        self.draw_rows(frame, body);
        let note = Paragraph::new(self.note.clone().unwrap_or_default()).wrap(Wrap { trim: true });
        frame.render_widget(note.style(Style::new().fg(palette::muted())), foot);
        match &self.modal {
            Some(Modal::Ip(_, form)) => form.draw(frame, area),
            Some(Modal::Make(_, form)) => form.draw(frame, area),
            Some(Modal::Confirm(question, _)) => {
                ask_box(frame, area, 64, std::slice::from_ref(question));
            }
            None => {}
        }
        if let Some((_, seconds)) = self.trial {
            let lines = [t!("netplan.trial", seconds = seconds).into_owned()];
            ask_box_with(frame, area, 64, &lines, &t!("netplan.trial_keys"));
        }
    }

    fn draw_rows(&self, frame: &mut Frame, area: Rect) {
        let message = match &self.interfaces {
            None => Some(t!("loading").into_owned()),
            Some(Err(reason)) => Some(t!("failed", reason = reason).into_owned()),
            Some(Ok(found)) if found.is_empty() => Some(t!("netplan.none").into_owned()),
            Some(Ok(_)) => None,
        };
        if let Some(message) = message {
            let text = Paragraph::new(message).wrap(Wrap { trim: true });
            return frame.render_widget(text, area);
        }
        let lines = self.rows().iter().enumerate().map(|(at, interface)| {
            let line = Line::from(row(interface));
            if at == self.cursor {
                line.style(Style::new().add_modifier(Modifier::REVERSED))
            } else {
                line
            }
        });
        let height = usize::from(area.height);
        let offset = self.cursor.saturating_sub(height.saturating_sub(1));
        sysdeck_panel::click::list(area, offset, self.rows().len(), self.cursor);
        let visible: Vec<_> = lines.skip(offset).take(height).collect();
        frame.render_widget(Paragraph::new(visible), area);
    }
}

fn row(interface: &Interface) -> String {
    let ip = &interface.ip.v4;
    let address = match ip.method {
        Method::Auto => "DHCP".to_owned(),
        _ => format_addresses(&ip.addresses),
    };
    let state = if interface.enabled {
        t!("netplan.on")
    } else {
        t!("netplan.off")
    };
    let over = interface.over.join(",");
    format!(
        "{:<16} {:<10} {:<4} {:<22} {:<14} {}",
        interface.name,
        interface.section.key(),
        state,
        address,
        over,
        interface.file,
    )
}
