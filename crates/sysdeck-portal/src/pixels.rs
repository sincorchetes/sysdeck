//! The side channel through which the compositor gives the pixels of a screen that this
//! program cannot read itself (`sysdeck-pixels`). It is the output of the program: taken once,
//! at the start, before anything else writes there.

use std::sync::OnceLock;

use sysdeck_capture::PixelChannel;

static CHANNEL: OnceLock<Option<PixelChannel>> = OnceLock::new();

/// The channel, if the compositor gave one.
pub fn channel() -> Option<PixelChannel> {
    CHANNEL.get_or_init(PixelChannel::from_output).clone()
}
