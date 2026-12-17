//! How strong a password is: weak, moderate or strong, and why, for the places that ask a person
//! to make one (the keyring, the passphrase of an SSH key). Everything is local: the dictionaries
//! and patterns of `zxcvbn` (MIT), no network, nothing sent, nothing kept.
//!
//! This only says what is easy to guess. It cannot know that a password was in a leak, and it is
//! not what protects a vault (that is the cost of the derivation, `keyring.md`).

use rust_i18n::t;
use zeroize::Zeroizing;
use zxcvbn::{Score, zxcvbn};

rust_i18n::i18n!("locales", fallback = "en-US");

/// What is looked at of a password: the rating takes time that grows with the length, and what
/// comes after this many characters cannot make the part before it any harder to guess.
pub const LONGEST: usize = 100;
/// Under this many characters nothing is better than weak.
pub const SHORTEST: usize = 8;
/// Under this many characters nothing is better than moderate.
pub const ENOUGH: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    Weak,
    Moderate,
    Strong,
}

/// Why a password is not stronger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Fewer than 12 characters.
    Short,
    /// Only one kind of character: letters of one case, or digits, or signs.
    OneKind,
    /// The same character three times in a row.
    Repeated,
    /// A word, a name, a keyboard walk or a date that is easy to guess.
    Guessable,
    /// It holds something the user is known by (the name of the entry, the user name...).
    HasOwn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub strength: Strength,
    pub reasons: Vec<Reason>,
}

fn kinds(password: &str) -> usize {
    [
        password.chars().any(|c| c.is_lowercase()),
        password.chars().any(|c| c.is_uppercase()),
        password.chars().any(|c| c.is_ascii_digit()),
        password.chars().any(|c| !c.is_alphanumeric()),
    ]
    .into_iter()
    .filter(|kind| *kind)
    .count()
}

fn repeats(password: &str) -> bool {
    let chars: Vec<char> = password.chars().collect();
    chars.windows(3).any(|w| w[0] == w[1] && w[1] == w[2])
}

fn has_own(password: &str, inputs: &[&str]) -> bool {
    let lower = password.to_lowercase();
    inputs
        .iter()
        .map(|input| input.trim().to_lowercase())
        .any(|input| input.chars().count() >= 3 && lower.contains(&input))
}

/// The strength of `password`. `own` is what the user is known by (the name of the entry, the
/// user name, the address), which a password must not be made of.
pub fn rate(password: &str, own: &[&str]) -> Verdict {
    let length = password.chars().count();
    // The copy that is rated is wiped; what `zxcvbn` makes inside is not in our hands.
    let rated: Zeroizing<String> = Zeroizing::new(password.chars().take(LONGEST).collect());
    let score = zxcvbn(&rated, own).score();

    let mut reasons = Vec::new();
    if length < ENOUGH {
        reasons.push(Reason::Short);
    }
    if length > 0 && kinds(&rated) == 1 {
        reasons.push(Reason::OneKind);
    }
    if repeats(&rated) {
        reasons.push(Reason::Repeated);
    }
    if score <= Score::Two && length > 0 {
        reasons.push(Reason::Guessable);
    }
    if has_own(&rated, own) {
        reasons.push(Reason::HasOwn);
    }

    let by_score = match score {
        Score::Zero | Score::One => Strength::Weak,
        Score::Two => Strength::Moderate,
        _ => Strength::Strong,
    };
    let by_length = if length < SHORTEST {
        Strength::Weak
    } else if length < ENOUGH {
        Strength::Moderate
    } else {
        Strength::Strong
    };
    // Made of what the user is known by, a password is no stronger than moderate.
    let own_cap = if reasons.contains(&Reason::HasOwn) {
        Strength::Moderate
    } else {
        Strength::Strong
    };
    Verdict {
        strength: by_score.min(by_length).min(own_cap),
        reasons,
    }
}

impl Strength {
    /// `weak`, `moderate` or `strong`, in the language of the user.
    pub fn word(self) -> String {
        match self {
            Self::Weak => t!("strength_weak"),
            Self::Moderate => t!("strength_moderate"),
            Self::Strong => t!("strength_strong"),
        }
        .into_owned()
    }

    /// Three marks, as many filled as the level.
    pub fn bar(self) -> &'static str {
        match self {
            Self::Weak => "\u{25a0}\u{25a1}\u{25a1}",
            Self::Moderate => "\u{25a0}\u{25a0}\u{25a1}",
            Self::Strong => "\u{25a0}\u{25a0}\u{25a0}",
        }
    }
}

impl Reason {
    pub fn word(self) -> String {
        match self {
            Self::Short => t!("reason_short"),
            Self::OneKind => t!("reason_one_kind"),
            Self::Repeated => t!("reason_repeated"),
            Self::Guessable => t!("reason_guessable"),
            Self::HasOwn => t!("reason_own"),
        }
        .into_owned()
    }
}

/// What a form shows under the box where a password is typed: `■□□ weak (short, easy to guess)`,
/// or `none` for what is empty.
pub fn describe(password: &str, own: &[&str]) -> String {
    if password.is_empty() {
        return t!("strength_none").into_owned();
    }
    let verdict = rate(password, own);
    let head = format!("{} {}", verdict.strength.bar(), verdict.strength.word());
    if verdict.reasons.is_empty() {
        return head;
    }
    let reasons: Vec<String> = verdict.reasons.iter().map(|r| r.word()).collect();
    format!("{head} ({})", reasons.join(", "))
}

#[cfg(test)]
mod tests;
