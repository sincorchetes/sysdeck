//! What the server says, turned into the panel's own terms: cleaned, bounded, and left out
//! where it cannot be acted on.

use pulseaudio::protocol::{
    CardInfo, ChannelVolume, Prop, Props, SinkInfo, SinkInputInfo, SourceInfo,
};

use crate::model::{Card, Device, MAX_CHANNELS, MAX_PROFILES, Profile, Stream, clean, plain};

fn volumes(volume: &ChannelVolume) -> Vec<u32> {
    volume
        .channels()
        .iter()
        .take(MAX_CHANNELS)
        .map(|v| v.as_u32())
        .collect()
}

fn text(prop: Option<&[u8]>) -> Option<String> {
    let bytes = prop?;
    let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    let text = String::from_utf8_lossy(bytes);
    (!text.is_empty()).then(|| clean(&text))
}

fn described(description: Option<&std::ffi::CStr>, fallback: &str) -> String {
    description
        .map(|d| clean(&d.to_string_lossy()))
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| clean(fallback))
}

pub(super) fn output(info: &SinkInfo, default: Option<&str>) -> Option<Device> {
    let id = info.name.to_str().ok().filter(|n| plain(n))?.to_owned();
    let port = info
        .ports
        .get(info.active_port)
        .and_then(|p| p.description.as_deref())
        .map(|d| clean(&d.to_string_lossy()));
    Some(Device {
        index: info.index,
        label: described(info.description.as_deref(), &id),
        output: true,
        volume: volumes(&info.cvolume),
        muted: info.muted,
        default: Some(id.as_str()) == default,
        port,
        id,
    })
}

/// Inputs, but not the monitors of the outputs, which are only there to record what plays.
pub(super) fn input(info: &SourceInfo, default: Option<&str>) -> Option<Device> {
    if info.monitor_of_sink_index.is_some() {
        return None;
    }
    let id = info.name.to_str().ok().filter(|n| plain(n))?.to_owned();
    let port = info
        .ports
        .get(info.active_port)
        .and_then(|p| p.description.as_deref())
        .map(|d| clean(&d.to_string_lossy()));
    Some(Device {
        index: info.index,
        label: described(info.description.as_deref(), &id),
        output: false,
        volume: volumes(&info.cvolume),
        muted: info.muted,
        default: Some(id.as_str()) == default,
        port,
        id,
    })
}

pub(super) fn stream(info: &SinkInputInfo) -> Stream {
    let app = text(info.props.get(Prop::ApplicationName)).unwrap_or_default();
    Stream {
        index: info.index,
        label: clean(&info.name.to_string_lossy()),
        app,
        volume: volumes(&info.cvolume),
        muted: info.muted,
        corked: info.corked,
    }
}

pub(super) fn card(info: &CardInfo) -> Option<Card> {
    let name = info.name.to_str().ok().filter(|n| plain(n))?;
    let profiles = info
        .profiles
        .iter()
        .take(MAX_PROFILES)
        .filter_map(|p| {
            let name = p.name.to_str().ok().filter(|n| plain(n))?;
            Some(Profile {
                name: name.to_owned(),
                label: described(p.description.as_deref(), name),
                available: p.available != 0,
            })
        })
        .collect();
    Some(Card {
        index: info.index,
        label: card_label(&info.props, name),
        profiles,
        active: info
            .active_profile
            .as_deref()
            .and_then(|a| a.to_str().ok())
            .filter(|a| plain(a))
            .map(str::to_owned),
    })
}

fn card_label(props: &Props, fallback: &str) -> String {
    text(props.get(Prop::DeviceDescription)).unwrap_or_else(|| clean(fallback))
}
