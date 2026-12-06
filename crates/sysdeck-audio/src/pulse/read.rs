//! Reading everything the panel shows, in one connection.

use pulseaudio::protocol::{
    CardInfoList, Command, ServerInfo, SinkInfoList, SinkInputInfoList, SourceInfoList,
};

use super::{map, wire::Conn};
use crate::{
    model::{MAX_CARDS, MAX_DEVICES, MAX_STREAMS, Snapshot, clean},
    sound::Trouble,
};

pub(super) fn snapshot() -> Result<Snapshot, Trouble> {
    let mut conn = Conn::open()?;
    let server: ServerInfo = conn.ask(&Command::GetServerInfo)?;
    let sinks: SinkInfoList = conn.ask(&Command::GetSinkInfoList)?;
    let sources: SourceInfoList = conn.ask(&Command::GetSourceInfoList)?;
    let streams: SinkInputInfoList = conn.ask(&Command::GetSinkInputInfoList)?;
    let cards: CardInfoList = conn.ask(&Command::GetCardInfoList)?;

    let name_of = |name: &Option<std::ffi::CString>| {
        name.as_ref()
            .and_then(|n| n.to_str().ok())
            .map(str::to_owned)
    };
    let (sink, source) = (
        name_of(&server.default_sink_name),
        name_of(&server.default_source_name),
    );
    let outputs = sinks.iter().filter_map(|s| map::output(s, sink.as_deref()));
    let inputs = sources
        .iter()
        .filter_map(|s| map::input(s, source.as_deref()));
    Ok(Snapshot {
        server: server
            .server_name
            .as_deref()
            .map(|n| clean(&n.to_string_lossy()))
            .unwrap_or_default(),
        devices: outputs.chain(inputs).take(MAX_DEVICES).collect(),
        streams: streams.iter().take(MAX_STREAMS).map(map::stream).collect(),
        cards: cards.iter().take(MAX_CARDS).filter_map(map::card).collect(),
    })
}
