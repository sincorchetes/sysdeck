//! The flags with one word that the window manager starts `sysdeck` with for the keys of the
//! keyboard (`--volume up`, `--brightness screen-up`, `--media next`, `--touchpad off`,
//! `--open mail`, `--radio wifi`): one step, with no screen.

use std::io;

use crate::osd::{self, Changed};

/// Does what the key asks. `None` if the flag is not one of the keys, so that the rest of the
/// command line is read as it always was.
pub async fn run(flag: &str, word: &str) -> Option<io::Result<()>> {
    Some(match flag {
        "--brightness" => brightness(word).await,
        "--volume" => volume(word).await,
        "--media" => media(word).await,
        "--touchpad" => touchpad(word).await,
        "--open" => open(word).await,
        "--radio" => radio(word).await,
        _ => return None,
    })
}

/// `sysdeck --brightness screen-up`: one step of a light, for the keys of the desktop, with no
/// screen. Without the Display module there is no such light to set.
#[cfg(feature = "display")]
async fn brightness(word: &str) -> io::Result<()> {
    use sysdeck_display::keys::{Light, step};
    let (light, direction) = Light::parse(word).ok_or_else(|| {
        io::Error::other(
            "usage: sysdeck --brightness screen-up|screen-down|keyboard-up|keyboard-down",
        )
    })?;
    let percent = step(std::path::Path::new("/"), light, direction)
        .await
        .map_err(io::Error::other)?;
    osd::show(match light {
        Light::Screen => Changed::Screen(percent),
        Light::Keyboard => Changed::Keyboard(percent),
    })
    .await;
    Ok(())
}

#[cfg(not(feature = "display"))]
async fn brightness(_: &str) -> io::Result<()> {
    Err(io::Error::other("this build has no Display module"))
}

/// `sysdeck --volume up`: the volume keys of the desktop, as `--brightness`.
#[cfg(feature = "audio")]
async fn volume(word: &str) -> io::Result<()> {
    use sysdeck_audio::keys::{Key, Left, press};
    let key = Key::parse(word).ok_or_else(|| {
        io::Error::other("usage: sysdeck --volume up|down|mute|mic-mute|noise-cancel")
    })?;
    osd::show(match press(key).await.map_err(io::Error::other)? {
        Left::Level { percent, muted } if key == Key::MicMute => {
            Changed::Microphone { percent, muted }
        }
        Left::Level { percent, muted } => Changed::Volume { percent, muted },
        Left::NoiseCancelling(on) => Changed::NoiseCancelling(on),
    })
    .await;
    Ok(())
}

#[cfg(not(feature = "audio"))]
async fn volume(_: &str) -> io::Result<()> {
    Err(io::Error::other("this build has no Audio module"))
}

/// `sysdeck --touchpad off`: only says it, for the window manager, which turned it off.
async fn touchpad(word: &str) -> io::Result<()> {
    let on = match word {
        "on" => true,
        "off" => false,
        _ => return Err(io::Error::other("usage: sysdeck --touchpad on|off")),
    };
    osd::show(Changed::Touchpad(on)).await;
    Ok(())
}

/// `sysdeck --media next`: the media keys, for whatever is playing.
#[cfg(feature = "audio")]
async fn media(word: &str) -> io::Result<()> {
    use sysdeck_audio::media::{Key, press};
    let key = Key::parse(word)
        .ok_or_else(|| io::Error::other("usage: sysdeck --media play-pause|next|previous|stop"))?;
    press(key).await.map_err(io::Error::other)
}

#[cfg(not(feature = "audio"))]
async fn media(_: &str) -> io::Result<()> {
    Err(io::Error::other("this build has no Audio module"))
}

/// `sysdeck --radio wifi|bluetooth|airplane`: the keys of the radios, and what they left, shown.
async fn radio(word: &str) -> io::Result<()> {
    use crate::radio::{Radio, press};
    let radio = Radio::parse(word)
        .ok_or_else(|| io::Error::other("usage: sysdeck --radio wifi|bluetooth|airplane"))?;
    if let Some(changed) = press(radio).await.map_err(io::Error::other)? {
        osd::show(changed).await;
    }
    Ok(())
}

/// `sysdeck --open mail`: the program the user chose for the mail or the web, started.
#[cfg(all(feature = "apps", feature = "mime"))]
async fn open(word: &str) -> io::Result<()> {
    use crate::open::{Opener, open};
    let opener =
        Opener::parse(word).ok_or_else(|| io::Error::other("usage: sysdeck --open mail|web"))?;
    open(opener).await.map_err(io::Error::other)
}

#[cfg(not(all(feature = "apps", feature = "mime")))]
async fn open(_: &str) -> io::Result<()> {
    Err(io::Error::other("this build has no Apps or MIME module"))
}
