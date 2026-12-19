//! A byte stream that one panel hands to the Terminal to show in a tab of its own: the serial
//! console of a virtual machine. The panel that has it never draws it; the Terminal does, with
//! the same rules as for a program in a pseudo-terminal (the sequences that reach outside the
//! panel are understood and dropped).

use std::io::{Read, Write};

/// A running stream, and how the tab that shows it is called. Dropping it ends the stream.
pub struct Attach {
    /// What the tab says. The Terminal cleans and cuts it again: it is not trusted.
    pub title: String,
    /// What is typed in the tab.
    pub input: Box<dyn Write + Send>,
    /// What comes out of the stream.
    pub output: Box<dyn Read + Send>,
}

impl std::fmt::Debug for Attach {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Attach")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PanelView;
    use ratatui::{Frame, layout::Rect};
    use std::{borrow::Cow, io};

    struct Bare;

    impl PanelView for Bare {
        fn id(&self) -> &'static str {
            "bare"
        }
        fn title(&self) -> Cow<'static, str> {
            Cow::Borrowed("bare")
        }
        fn icon(&self) -> &'static str {
            "x"
        }
        fn draw(&mut self, _frame: &mut Frame, _area: Rect) {}
    }

    #[test]
    fn a_panel_asks_for_no_stream_and_gives_back_the_one_it_cannot_show() {
        let mut bare = Bare;
        assert!(bare.take_stream().is_none());
        let attach = Attach {
            title: "console".into(),
            input: Box::new(io::sink()),
            output: Box::new(io::empty()),
        };
        let back = bare.open_stream(attach).unwrap_err();
        assert_eq!(back.title, "console");
        assert_eq!(format!("{back:?}"), "Attach");
    }
}
