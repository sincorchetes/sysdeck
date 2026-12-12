//! What of the sound is recorded with the screen: nothing, what the microphone hears, what the
//! machine plays (the monitor of the output the user has by default) or both mixed.

/// The names that the sound server of the session gives to the default input and to the
/// monitor of the default output, which it makes up when the devices change.
const MICROPHONE: &str = "default";
const DESKTOP: &str = "@DEFAULT_MONITOR@";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sound {
    #[default]
    Nothing,
    Microphone,
    Desktop,
    Both,
}

impl Sound {
    /// `mic`, `desktop` or `both`: what the compositor tells the recorder. Nothing else.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "mic" => Some(Self::Microphone),
            "desktop" => Some(Self::Desktop),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    /// The inputs of the sound server to take, in the order they are mixed.
    pub fn sources(self) -> &'static [&'static str] {
        match self {
            Self::Nothing => &[],
            Self::Microphone => &[MICROPHONE],
            Self::Desktop => &[DESKTOP],
            Self::Both => &[MICROPHONE, DESKTOP],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_the_compositor_are_three_and_nothing_else_is_a_sound() {
        assert_eq!(Sound::parse("mic"), Some(Sound::Microphone));
        assert_eq!(Sound::parse("desktop"), Some(Sound::Desktop));
        assert_eq!(Sound::parse("both"), Some(Sound::Both));
        for other in [
            "",
            "none",
            "Mic",
            "microphone",
            "all",
            "default",
            "@DEFAULT_MONITOR@",
        ] {
            assert_eq!(Sound::parse(other), None, "{other}");
        }
    }

    #[test]
    fn each_sound_takes_its_inputs_and_both_takes_the_two_in_order() {
        assert!(Sound::Nothing.sources().is_empty());
        assert_eq!(Sound::Microphone.sources(), ["default"]);
        assert_eq!(Sound::Desktop.sources(), ["@DEFAULT_MONITOR@"]);
        assert_eq!(Sound::Both.sources(), ["default", "@DEFAULT_MONITOR@"]);
        assert_eq!(Sound::default(), Sound::Nothing);
    }
}
