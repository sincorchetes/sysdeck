//! What the bar shows of the sound: the level and the mute of the output in use, read from
//! the same server and with the same rules as the panel (see [`crate::pulse`]). Nothing here
//! changes the server.

use tokio::sync::mpsc;

pub mod menu;
pub mod noise;

use crate::{
    model::{Snapshot, percent},
    pulse::{read, watch},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Output {
    /// The volume, in percent (it can pass a hundred).
    pub percent: u32,
    pub muted: bool,
}

/// The output the server uses, if it has one. Blocks while it asks.
pub fn read() -> Option<Output> {
    read::snapshot()
        .ok()
        .and_then(|snapshot| output_of(&snapshot))
}

/// Sends `()` for each thing that changes in the server, until the receiver is gone or the
/// connection is lost. Blocks.
pub fn follow(events: &mpsc::Sender<()>) {
    let _ = watch::follow(events);
}

fn output_of(snapshot: &Snapshot) -> Option<Output> {
    snapshot
        .devices
        .iter()
        .find(|device| device.output && device.default)
        .map(|device| Output {
            percent: percent(&device.volume),
            muted: device.muted,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Device;

    fn device(output: bool, default: bool, volume: u32, muted: bool) -> Device {
        Device {
            index: 0,
            id: "d".into(),
            label: "d".into(),
            output,
            volume: vec![volume, volume],
            muted,
            default,
            port: None,
        }
    }

    fn snapshot(devices: Vec<Device>) -> Snapshot {
        Snapshot {
            server: String::new(),
            devices,
            streams: vec![],
            cards: vec![],
        }
    }

    #[test]
    fn the_output_in_use_is_the_one_that_counts_not_an_input_nor_another_output() {
        let both = snapshot(vec![
            device(true, false, 0x10000, false),
            device(false, true, 0x10000, true),
            device(true, true, 0x8000, true),
        ]);
        let output = output_of(&both).unwrap();
        assert_eq!((output.percent, output.muted), (50, true));
    }

    #[test]
    fn with_no_output_in_use_there_is_nothing() {
        assert_eq!(output_of(&snapshot(vec![])), None);
        assert_eq!(
            output_of(&snapshot(vec![device(true, false, 0x10000, false)])),
            None
        );
    }
}
