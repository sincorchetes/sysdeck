//! Which of the types that a selection is offered as is the one to keep, if any. The types come
//! from the program that copied, so how many are looked at and how long they may be is bounded.

use crate::history::Limits;

/// The hint that password managers put next to a secret: what has it is never kept.
pub const SECRET_HINT: &str = "x-kde-passwordManagerHint";

/// Most types looked at in one offer.
pub const MOST_TYPES: usize = 64;
/// Longest type kept; a longer one is not a type.
pub const LONGEST_TYPE: usize = 100;

/// A text, best first.
const TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
    "TEXT",
];
/// An image, best first.
const IMAGE: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];

/// What to read of an offer, and how much of it at most.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub mime: String,
    pub image: bool,
    pub limit: usize,
}

/// The type to read from `offered`: a text if there is one, else an image if images are kept;
/// nothing if the offer carries the hint of a secret, if what it offers is not kept, or if what
/// is wanted is off (`reads` says it: a paused history reads nothing).
pub fn pick(offered: &[String], reads: Reads) -> Option<Pick> {
    let offered: Vec<&str> = offered
        .iter()
        .take(MOST_TYPES)
        .map(String::as_str)
        .filter(|mime| mime.len() <= LONGEST_TYPE)
        .collect();
    if offered.contains(&SECRET_HINT) {
        return None;
    }
    let first = |wanted: &[&'static str]| -> Option<&'static str> {
        wanted.iter().find(|mime| offered.contains(mime)).copied()
    };
    if let (Some(limit), Some(mime)) = (reads.text, first(&TEXT)) {
        return Some(Pick {
            mime: mime.to_owned(),
            image: false,
            limit,
        });
    }
    let (limit, mime) = (reads.image?, first(&IMAGE)?);
    Some(Pick {
        mime: mime.to_owned(),
        image: true,
        limit,
    })
}

/// Keeps the type an offer says it has, if there is room for it and it is a type: what a program
/// says of what it offers is bounded before it is kept.
pub fn remember(types: &mut Vec<String>, mime: String) {
    if types.len() < MOST_TYPES && mime.len() <= LONGEST_TYPE {
        types.push(mime);
    }
}

/// How much of each kind is read now: `None` is not read at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reads {
    pub text: Option<usize>,
    pub image: Option<usize>,
}

impl Reads {
    /// What the limits say, with nothing read while `paused`.
    pub fn of(limits: Limits, paused: bool) -> Self {
        if paused {
            return Self {
                text: None,
                image: None,
            };
        }
        Self {
            text: Some(limits.text_bytes),
            image: limits.images.then_some(limits.image_bytes),
        }
    }
}

#[cfg(test)]
mod tests;
