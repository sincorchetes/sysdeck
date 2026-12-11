//! Sharing the screen without `unsafe` needs a buffer of the graphics card that the compositor
//! can draw into **and** the portal can read (`docs/design/screencast.md`). This says whether a
//! card has one. It only makes buffers of its own and shows nothing.

#![forbid(unsafe_code)]

use std::fs::{self, OpenOptions};
use std::process::ExitCode;

use gbm::{BufferObjectFlags as Flags, Device, Format};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const MARK: u8 = 0x5a;

/// What one kind of buffer allows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Found {
    made: bool,
    /// Whether it can be handed to another program.
    shared: bool,
    /// Whether what is written in it is read back.
    read: bool,
}

/// A buffer serves if it is drawable, can be handed over and can be read.
fn serves(drawable: bool, found: Found) -> bool {
    drawable && found.made && found.shared && found.read
}

/// The cards, by their render nodes.
fn nodes() -> Vec<String> {
    let entries = fs::read_dir("/dev/dri").into_iter().flatten().flatten();
    let mut nodes: Vec<String> = entries
        .map(|entry| entry.path().display().to_string())
        .filter(|path| path.contains("/renderD"))
        .collect();
    nodes.sort();
    nodes
}

fn try_kind(device: &Device<fs::File>, flags: Flags) -> Result<Found, String> {
    let mut buffer = device
        .create_buffer_object::<()>(WIDTH, HEIGHT, Format::Xrgb8888, flags)
        .map_err(|error| error.to_string())?;
    let written = buffer.map_mut(0, 0, WIDTH, HEIGHT, |mapped| {
        mapped.buffer_mut().fill(MARK);
    });
    let read = written.is_ok()
        && buffer
            .map(0, 0, WIDTH, HEIGHT, |mapped| {
                mapped.buffer().first() == Some(&MARK)
            })
            .unwrap_or(false);
    Ok(Found {
        made: true,
        shared: buffer.fd().is_ok(),
        read,
    })
}

/// Whether the card of a node has a buffer that serves.
fn check(node: &str) -> Result<bool, String> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(node)
        .map_err(|error| error.to_string())?;
    let device = Device::new(file).map_err(|error| error.to_string())?;
    println!("{node}: driver {}", device.backend_name());
    let kinds = [
        ("drawable", true, Flags::RENDERING),
        ("drawable, linear", true, Flags::RENDERING | Flags::LINEAR),
        ("linear only", false, Flags::LINEAR),
    ];
    let mut good = false;
    for (name, drawable, flags) in kinds {
        match try_kind(&device, flags) {
            Ok(found) => {
                good |= serves(drawable, found);
                println!(
                    "  {name:<18} made: yes  shared: {}  read: {}",
                    word(found.shared),
                    word(found.read)
                );
            }
            Err(error) => println!("  {name:<18} made: no ({error})"),
        }
    }
    Ok(good)
}

fn word(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

fn main() -> ExitCode {
    let mut good = false;
    for node in nodes() {
        match check(&node) {
            Ok(serves) => good |= serves,
            Err(error) => println!("{node}: {error}"),
        }
    }
    if good {
        println!("\nAPTO: this machine can share the screen without unsafe code.");
        ExitCode::SUCCESS
    } else {
        println!("\nNO APTO: no buffer here can be both drawn into and read.");
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_drawable_buffer_that_is_shared_and_read_serves() {
        let all = Found {
            made: true,
            shared: true,
            read: true,
        };
        assert!(serves(true, all));
        assert!(!serves(false, all));
        assert!(!serves(true, Found { made: false, ..all }));
        assert!(!serves(
            true,
            Found {
                shared: false,
                ..all
            }
        ));
        assert!(!serves(true, Found { read: false, ..all }));
        assert!(!serves(true, Found::default()));
    }
}
