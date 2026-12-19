//! Where the recovery key is shown and the groups are typed back.

pub trait Console {
    /// Shown to the person. The recovery key goes through here, once.
    fn tell(&mut self, text: &str);

    /// A line typed after `prompt`; `None` when there is nobody to type it.
    fn ask(&mut self, prompt: &str) -> Option<String>;
}
