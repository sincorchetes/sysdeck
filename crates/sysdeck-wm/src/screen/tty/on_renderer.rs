//! The renderer that draws for a card, and what the cards after the first need of the first.

use sysdeck_compositor::backend::allocator::format::FormatSet;
use sysdeck_compositor::backend::allocator::gbm::GbmDevice;
use sysdeck_compositor::backend::drm::{DrmDeviceFd, DrmNode};

/// What the cards after the first need of the first: it draws for them, and the buffers they
/// show are made for what it can draw into.
pub struct Primary {
    pub(super) node: DrmNode,
    pub(super) gbm: GbmDevice<DrmDeviceFd>,
    pub(super) formats: FormatSet,
}

/// Runs `$body` with the renderer that draws for a card: the card's own for the first, and for
/// the others one that draws on the first card and copies to theirs, so that what a program
/// drew on the first card can be shown on another. `$body` gives a `Result`.
macro_rules! on_renderer {
    ($card:expr, $renderer:ident => $body:expr) => {{
        if $card.index == 0 {
            match $card.gpus.single_renderer(&$card.node) {
                Ok(mut guard) => {
                    let $renderer: &mut ::sysdeck_compositor::backend::renderer::gles::GlesRenderer =
                        guard.as_mut();
                    $body
                }
                Err(error) => Err(Box::<dyn ::std::error::Error>::from(error)),
            }
        } else {
            let format = ::sysdeck_compositor::backend::allocator::Fourcc::Argb8888;
            match $card.gpus.renderer(&$card.primary, &$card.node, format) {
                Ok(mut guard) => {
                    let $renderer = &mut guard;
                    $body
                }
                Err(error) => Err(Box::<dyn ::std::error::Error>::from(error)),
            }
        }
    }};
}
