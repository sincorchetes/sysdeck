//! Putting an entry back on the clipboard, behind a trait so that the tests need no screen.

use std::thread;

use crate::history::Content;

pub trait Put: Send + Sync {
    /// Offers `content` to whoever pastes. It returns at once; what is offered stays until
    /// another program copies something else.
    fn put(&self, content: &Content) -> Result<(), String>;
}

/// The clipboard of the session, through `sysdeck-clipboard`: a thread of its own serves it.
pub struct OnClipboard;

impl Put for OnClipboard {
    fn put(&self, content: &Content) -> Result<(), String> {
        let content = content.clone();
        thread::Builder::new()
            .name("clipboard-offer".into())
            .spawn(move || {
                let kept = match &content {
                    Content::Text(text) => sysdeck_clipboard::keep_text(text),
                    Content::Image { mime, bytes } => sysdeck_clipboard::keep(mime, bytes.to_vec()),
                };
                if let Err(error) = kept {
                    eprintln!("sysdeck-clipboardd: it could not be put back: {error}");
                }
            })
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}
