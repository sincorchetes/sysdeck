//! The words of a program that has a catalog. `Words` borrows its texts, and a catalog gives
//! them as `String`s, so they are kept here while the table of the program is read.

use crate::spec::Words;

/// The keys a catalog gives, in the order of the fields of `Words`.
pub const KEYS: [&str; 12] = [
    "usage",
    "options",
    "help",
    "version",
    "unknown_option",
    "missing_value",
    "takes_no_value",
    "unexpected",
    "not_text",
    "too_many",
    "too_long",
    "try_help",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedWords {
    usage: String,
    options: String,
    help: String,
    version: String,
    unknown_option: String,
    missing_value: String,
    takes_no_value: String,
    unexpected: String,
    not_text: String,
    too_many: String,
    too_long: String,
    try_help: String,
}

impl OwnedWords {
    /// Asks `word` for each of the `KEYS`.
    pub fn from_fn(word: impl Fn(&str) -> String) -> Self {
        Self {
            usage: word("usage"),
            options: word("options"),
            help: word("help"),
            version: word("version"),
            unknown_option: word("unknown_option"),
            missing_value: word("missing_value"),
            takes_no_value: word("takes_no_value"),
            unexpected: word("unexpected"),
            not_text: word("not_text"),
            too_many: word("too_many"),
            too_long: word("too_long"),
            try_help: word("try_help"),
        }
    }

    pub fn words(&self) -> Words<'_> {
        Words {
            usage: &self.usage,
            options: &self.options,
            help: &self.help,
            version: &self.version,
            unknown_option: &self.unknown_option,
            missing_value: &self.missing_value,
            takes_no_value: &self.takes_no_value,
            unexpected: &self.unexpected,
            not_text: &self.not_text,
            too_many: &self.too_many,
            too_long: &self.too_long,
            try_help: &self.try_help,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_field_is_the_word_of_its_own_key() {
        let owned = OwnedWords::from_fn(str::to_owned);
        let words = owned.words();
        let fields = [
            words.usage,
            words.options,
            words.help,
            words.version,
            words.unknown_option,
            words.missing_value,
            words.takes_no_value,
            words.unexpected,
            words.not_text,
            words.too_many,
            words.too_long,
            words.try_help,
        ];
        assert_eq!(fields, KEYS);
    }

    #[test]
    fn the_english_words_are_what_a_catalog_in_english_gives() {
        let english = Words::EN;
        let owned = OwnedWords::from_fn(|key| {
            match key {
                "usage" => english.usage,
                "options" => english.options,
                "help" => english.help,
                "version" => english.version,
                "unknown_option" => english.unknown_option,
                "missing_value" => english.missing_value,
                "takes_no_value" => english.takes_no_value,
                "unexpected" => english.unexpected,
                "not_text" => english.not_text,
                "too_many" => english.too_many,
                "too_long" => english.too_long,
                _ => english.try_help,
            }
            .to_owned()
        });
        assert_eq!(owned.words(), english);
    }
}
