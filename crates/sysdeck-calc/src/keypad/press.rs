//! What pressing a key does to the calculator: the same as typing it.

use super::Press;
use crate::state::Calculator;

impl Calculator {
    pub fn press(&mut self, press: Press) {
        match press {
            Press::Text(text) => text.chars().for_each(|c| self.type_char(c)),
            Press::Decimal => self.type_char(self.decimal_char()),
            Press::Do(action) => self.act(action),
        }
    }
}
