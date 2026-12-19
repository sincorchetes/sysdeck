//! The API every panel of the sysdeck TUI is written against.
//!
//! A panel is its own crate that implements [`PanelView`]; the `sysdeck` binary
//! lists the panels it was built with and drives them through this trait. This
//! crate holds no D-Bus code and no panel logic.

rust_i18n::i18n!("locales", fallback = "en-US");

mod ask_box;
mod attach;
mod backdrop;
mod behavior_rows;
pub mod click;
mod format;
pub mod hints;
mod hints_draw;
mod ip_form;
mod ip_form_draw;
mod job;
mod line_form;
mod line_form_draw;
mod load;
mod login_form;
mod login_form_draw;
pub mod look;
mod option_form;
mod option_form_draw;
pub mod palette;
mod panel;
mod placeholder;
mod scroll;
mod secret_form;
mod secret_form_draw;
mod shortcuts;
mod tabbed;
mod visibility;

pub use ask_box::{ask_box, ask_box_titled, ask_box_with};
pub use attach::Attach;
pub use backdrop::Backdrop;
pub use behavior_rows::{
    BEHAVIOR_ROWS, Behavior, MAC_ROW, PRIORITY_ROW, automatic, behavior_rows, read_behavior,
};
pub use format::{human_bytes, human_duration, human_rate};
pub use hints_draw::{box_line, draw as draw_hints, line as hint_line};
pub use ip_form::{IpForm, Outcome as FormOutcome};
pub use job::{Job, Message, Outbox, Update};
pub use line_form::{LineForm, LineOutcome};
pub use load::Load;
pub use login_form::{LoginForm, LoginOutcome};
pub use option_form::{OptionForm, OptionOutcome, OptionRow, Setting};
pub use panel::{Focus, PanelView};
pub use placeholder::Placeholder;
pub use scroll::{PAGE, Scroll};
pub use secret_form::{MAX_SECRET, SecretForm, SecretOutcome};
pub use shortcuts::{Shortcut, ShortcutGroup};
pub use tabbed::Tabbed;
pub use visibility::{Seen, Visibility};
