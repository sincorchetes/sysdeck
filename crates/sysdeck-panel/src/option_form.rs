//! A box with a list of settings, each a switch, a choice among a few or a short text, for
//! the panels that edit what a profile says. The panel says what the rows are and checks
//! what was chosen; this holds the keys and the box. Drawing is in
//! [`crate::option_form_draw`].

use crossterm::event::KeyCode;

/// What a row holds.
pub enum Setting {
    Toggle(bool),
    /// One of `options`, by index.
    Choice {
        options: Vec<String>,
        at: usize,
    },
    /// Shown and never changed.
    Fixed(String),
    /// Text of which only some characters are taken, up to `max` bytes. `empty` is what an
    /// empty value means, shown while it is not being typed.
    Text {
        value: String,
        allowed: fn(char) -> bool,
        max: usize,
        empty: String,
        /// Whether what is typed is secret: it is shown as stars.
        hidden: bool,
    },
}

pub struct OptionRow {
    pub(crate) label: String,
    pub(crate) setting: Setting,
}

impl OptionRow {
    pub fn toggle(label: impl Into<String>, on: bool) -> Self {
        Self {
            label: label.into(),
            setting: Setting::Toggle(on),
        }
    }

    pub fn choice(label: impl Into<String>, options: Vec<String>, at: usize) -> Self {
        Self {
            label: label.into(),
            setting: Setting::Choice { options, at },
        }
    }
    /// A value that is only there to be read.
    pub fn fixed(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            setting: Setting::Fixed(value.into()),
        }
    }

    /// A secret (a password, a PIN): anything printable up to `max` bytes, shown as stars.
    /// `empty` is what leaving it empty means ("unchanged", for example).
    pub fn secret(label: impl Into<String>, max: usize, empty: impl Into<String>) -> Self {
        let mut row = Self::text(label, "", |c| !c.is_control(), max, empty);
        if let Setting::Text { hidden, .. } = &mut row.setting {
            *hidden = true;
        }
        row
    }

    pub fn text(
        label: impl Into<String>,
        value: impl Into<String>,
        allowed: fn(char) -> bool,
        max: usize,
        empty: impl Into<String>,
    ) -> Self {
        Self {
            label: label.into(),
            setting: Setting::Text {
                value: value.into(),
                allowed,
                max,
                empty: empty.into(),
                hidden: false,
            },
        }
    }
}

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum OptionOutcome {
    /// Still on screen.
    Open,
    Cancelled,
    /// `Enter`: the panel checks the rows, then calls [`OptionForm::refuse`] or
    /// [`OptionForm::ask`].
    Review,
    /// A yes to the question: save what is in the rows.
    Apply,
}

pub struct OptionForm {
    pub(crate) title: String,
    pub(crate) rows: Vec<OptionRow>,
    pub(crate) focus: usize,
    /// Why the last review was not taken.
    pub(crate) refusal: Option<String>,
    /// The question waiting for a yes.
    pub(crate) question: Option<String>,
    /// What the line below says when there is nothing else to say, if not the usual keys.
    pub(crate) hint: Option<String>,
    /// Every value is shown whole, in a wider box, not only the one under the cursor.
    pub(crate) whole: bool,
}

impl OptionForm {
    pub fn new(title: impl Into<String>, rows: Vec<OptionRow>) -> Self {
        Self {
            title: title.into(),
            rows,
            focus: 0,
            refusal: None,
            question: None,
            hint: None,
            whole: false,
        }
    }

    /// Says in the line below what the keys do here, where the usual words would not fit
    /// (a form whose Enter does not save).
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Shows every value whole, for a form whose point is to read what is there.
    #[must_use]
    pub fn showing_whole_values(mut self) -> Self {
        self.whole = true;
        self
    }

    /// The row the cursor is on.
    pub fn focus_row(&self) -> usize {
        self.focus
    }

    /// Draws the form, in a box in the middle of `area`.
    pub fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        crate::option_form_draw::draw(self, frame, area);
    }

    /// The switch of a row (`false` if it is not one).
    pub fn toggled(&self, row: usize) -> bool {
        matches!(self.rows.get(row), Some(OptionRow { setting: Setting::Toggle(on), .. }) if *on)
    }

    /// The index chosen in a row (0 if it is not a choice).
    pub fn chosen(&self, row: usize) -> usize {
        match self.rows.get(row).map(|r| &r.setting) {
            Some(Setting::Choice { at, .. }) => *at,
            _ => 0,
        }
    }

    /// The text of a row (empty if it is not one).
    pub fn typed(&self, row: usize) -> &str {
        match self.rows.get(row).map(|r| &r.setting) {
            Some(Setting::Text { value, .. }) => value,
            _ => "",
        }
    }

    /// Puts `text` in a row that holds text, or in one that is only shown. It is refused (and
    /// the row stays as it was) if it does not fit the row: too long, or with characters the
    /// row does not take. Other rows are left alone. Says whether it was taken.
    pub fn set_text(&mut self, row: usize, text: &str) -> bool {
        match self.rows.get_mut(row).map(|r| &mut r.setting) {
            Some(Setting::Text {
                value,
                allowed,
                max,
                ..
            }) if text.len() <= *max && text.chars().all(*allowed) => {
                text.clone_into(value);
                true
            }
            Some(Setting::Fixed(shown)) => {
                text.clone_into(shown);
                true
            }
            _ => false,
        }
    }

    /// Says why the rows cannot be saved and puts the cursor on the one to blame.
    pub fn refuse(&mut self, row: usize, reason: impl Into<String>) {
        self.focus = row.min(self.rows.len().saturating_sub(1));
        self.refusal = Some(reason.into());
    }

    /// Asks for a yes before saving.
    pub fn ask(&mut self, question: impl Into<String>) {
        self.question = Some(question.into());
    }

    pub fn handle_key(&mut self, code: KeyCode) -> OptionOutcome {
        if self.question.take().is_some() {
            return if code == KeyCode::Char('y') {
                OptionOutcome::Apply
            } else {
                OptionOutcome::Open
            };
        }
        self.refusal = None;
        match code {
            KeyCode::Esc => return OptionOutcome::Cancelled,
            KeyCode::Enter => return OptionOutcome::Review,
            KeyCode::Tab | KeyCode::Down => self.step(1),
            KeyCode::BackTab | KeyCode::Up => self.step(-1),
            KeyCode::Right => self.choose(1),
            KeyCode::Left => self.choose(-1),
            KeyCode::Char(' ') if self.is_choice() => self.choose(1),
            KeyCode::Char(c) => self.type_char(c),
            KeyCode::Backspace => {
                if let Some(Setting::Text { value, .. }) = self.setting() {
                    value.pop();
                }
            }
            _ => {}
        }
        OptionOutcome::Open
    }

    fn setting(&mut self) -> Option<&mut Setting> {
        self.rows.get_mut(self.focus).map(|row| &mut row.setting)
    }

    fn is_choice(&self) -> bool {
        !matches!(
            self.rows.get(self.focus).map(|r| &r.setting),
            Some(Setting::Text { .. }) | None
        )
    }

    fn step(&mut self, delta: isize) {
        let len = self.rows.len();
        if len > 0 {
            self.focus = (self.focus + len).saturating_add_signed(delta) % len;
        }
    }

    fn choose(&mut self, delta: isize) {
        match self.setting() {
            Some(Setting::Toggle(on)) => *on = !*on,
            Some(Setting::Choice { options, at }) if !options.is_empty() => {
                *at = (*at + options.len()).saturating_add_signed(delta) % options.len();
            }
            _ => {}
        }
    }

    fn type_char(&mut self, c: char) {
        if let Some(Setting::Text {
            value,
            allowed,
            max,
            ..
        }) = self.setting()
            && allowed(c)
            && value.len() + c.len_utf8() <= *max
        {
            value.push(c);
        }
    }
}

#[cfg(test)]
mod tests;
