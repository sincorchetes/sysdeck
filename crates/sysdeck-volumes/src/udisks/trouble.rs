//! Why something was not done, and what the bus says made into words for the person.

use crate::props::{MAX_ERROR, clean_to};

/// Why something was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// UDisks2 is not running.
    NoService,
    /// The words of the system, or of the checks made before asking.
    Other(String),
}

impl Trouble {
    pub fn other(text: &str) -> Self {
        Self::Other(text.to_owned())
    }
}

/// Maps what the bus says to a [`Trouble`]: a missing service is told apart, and the words of
/// UDisks2 are cleaned.
pub fn trouble(error: zbus::Error) -> Trouble {
    let missing = match &error {
        zbus::Error::FDO(e) => matches!(
            **e,
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, _, _) => matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
        ),
        _ => false,
    };
    if missing {
        return Trouble::NoService;
    }
    // The words are what follows the name of the error, which is what a service that answers
    // `name: words` says; and an error with no words of its own is still named.
    let text = error.to_string();
    let words = text
        .split_once(": ")
        .map_or(text.as_str(), |(_, rest)| rest);
    let words = if words.trim().is_empty() {
        text.as_str()
    } else {
        words
    };
    Trouble::Other(clean_to(words, MAX_ERROR))
}

#[cfg(test)]
mod tests {
    use zbus::fdo;

    use super::*;

    #[test]
    fn a_service_that_is_not_there_is_told_apart() {
        for error in [
            fdo::Error::ServiceUnknown("x".into()),
            fdo::Error::NameHasNoOwner("x".into()),
        ] {
            assert_eq!(
                trouble(zbus::Error::FDO(Box::new(error))),
                Trouble::NoService
            );
        }
    }

    #[test]
    fn what_else_goes_wrong_is_said_in_its_own_words_and_cleaned() {
        let failed = zbus::Error::FDO(Box::new(fdo::Error::Failed("it\u{7} broke".into())));
        assert_eq!(trouble(failed), Trouble::Other("it  broke".into()));
        let text = trouble(zbus::Error::Failure("plain words".into()));
        assert_eq!(text, Trouble::Other("plain words".into()));
    }

    #[test]
    fn a_trouble_can_be_made_from_a_word() {
        assert_eq!(Trouble::other("x"), Trouble::Other("x".into()));
    }
}

#[cfg(test)]
mod method_errors {
    use zbus::{Message, names::OwnedErrorName};

    use super::*;

    fn method_error(name: &str, words: Option<&str>) -> zbus::Error {
        let message = Message::method_call("/", "Ping").build(&()).unwrap();
        let name = OwnedErrorName::try_from(name).unwrap();
        zbus::Error::MethodError(name, words.map(str::to_owned), message)
    }

    #[test]
    fn a_missing_service_is_told_apart_whatever_the_words() {
        for name in [
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "org.freedesktop.DBus.Error.NameHasNoOwner",
        ] {
            assert_eq!(
                trouble(method_error(name, Some("no such name"))),
                Trouble::NoService
            );
        }
    }

    #[test]
    fn the_words_of_udisks_are_said_cleaned_and_a_missing_one_is_not_blank() {
        let denied = method_error(
            "org.freedesktop.UDisks2.Error.NotAuthorized",
            Some("not\u{7} allowed"),
        );
        assert_eq!(trouble(denied), Trouble::Other("not  allowed".into()));
        let silent = method_error("org.freedesktop.UDisks2.Error.Failed", Some(""));
        let Trouble::Other(text) = trouble(silent) else {
            panic!("it is a trouble");
        };
        assert!(
            !text.trim().is_empty(),
            "an empty message says nothing: {text:?}"
        );
        let none = method_error("org.freedesktop.UDisks2.Error.Failed", None);
        assert!(matches!(trouble(none), Trouble::Other(t) if !t.trim().is_empty()));
    }
}

#[cfg(test)]
mod error_bound_tests {
    use super::*;

    #[test]
    fn what_udisks2_says_went_wrong_is_kept_far_longer_than_a_property() {
        let long = "w".repeat(MAX_ERROR + 100);
        let Trouble::Other(text) = trouble(zbus::Error::Failure(format!("it: {long}"))) else {
            panic!("a trouble with words");
        };
        assert_eq!(text.chars().count(), MAX_ERROR);
        const { assert!(MAX_ERROR > crate::props::MAX_TEXT * 2) };
    }

    #[test]
    fn the_words_have_no_control_characters_and_are_cut_where_they_are_told() {
        assert_eq!(clean_to("a\nb\u{7}c", 10), "a b c");
        assert_eq!(clean_to("abcdef", 3), "abc");
        assert_eq!(crate::props::clean("abcdef"), "abcdef");
    }
}

#[cfg(test)]
mod method_error_tests {
    use super::*;

    fn method_error(words: Option<&str>) -> zbus::Error {
        let message = zbus::Message::method_call("/org/example", "Method")
            .build(&())
            .expect("a message");
        let name = zbus::names::OwnedErrorName::try_from("org.example.Error.Failed").unwrap();
        zbus::Error::MethodError(name, words.map(str::to_owned), message)
    }

    #[test]
    fn the_words_of_the_service_are_what_is_said_and_an_error_with_none_is_still_named() {
        assert_eq!(
            trouble(method_error(Some("Device is busy"))),
            Trouble::other("Device is busy")
        );
        let Trouble::Other(named) = trouble(method_error(Some(""))) else {
            panic!("a trouble with words");
        };
        assert!(named.contains("org.example.Error.Failed"), "{named}");
        let Trouble::Other(none) = trouble(method_error(None)) else {
            panic!("a trouble with words");
        };
        assert!(
            !none.trim().is_empty(),
            "an error with no words is still named"
        );
    }
}
