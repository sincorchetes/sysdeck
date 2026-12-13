//! How much the encoder keeps of each picture: more is a bigger file.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Quality {
    Low,
    #[default]
    Medium,
    High,
}

impl Quality {
    /// `low`, `medium` or `high`: what the compositor tells the recorder. Nothing else.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    /// The constant rate factor of the encoder: the lower, the better the picture.
    pub fn crf(self) -> &'static str {
        match self {
            Self::Low => "28",
            Self::Medium => "23",
            Self::High => "18",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_words_are_the_three_levels_and_nothing_else_is() {
        assert_eq!(Quality::parse("low"), Some(Quality::Low));
        assert_eq!(Quality::parse("medium"), Some(Quality::Medium));
        assert_eq!(Quality::parse("high"), Some(Quality::High));
        for other in ["", "Low", "ultra", "18", "low "] {
            assert_eq!(Quality::parse(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_better_picture_has_a_lower_factor_and_the_usual_one_is_the_default() {
        let factor = |quality: Quality| quality.crf().parse::<u32>().unwrap();
        assert!(factor(Quality::High) < factor(Quality::Medium));
        assert!(factor(Quality::Medium) < factor(Quality::Low));
        assert_eq!(Quality::default().crf(), "23");
    }
}
