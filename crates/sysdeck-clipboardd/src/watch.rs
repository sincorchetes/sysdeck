//! Following the selection of the clipboard through `wlr-data-control`, with no window: each time
//! a program copies, what is offered is looked at (`choose`), read through a pipe with a limit
//! and a time (`read`), and kept (`history`). It runs on a thread of its own, and every read of
//! a program that is slow runs on another, so one program cannot stop the rest. The protocol
//! itself is `sysdeck_client_toolkit::data_control`; what to keep is decided here.

use std::{
    os::fd::AsFd,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use sysdeck_client_toolkit::{
    data_control::{
        DataControlManagerState, device::DataControlDeviceHandler, offer::DataControlOffer,
    },
    delegate_data_control,
    reexports::client::{
        Connection, Dispatch, Proxy, QueueHandle,
        globals::{GlobalListContents, registry_queue_init},
        protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
    },
};
use zeroize::Zeroizing;

use crate::{capture, choose, choose::remember, history::History, read};

/// The history, as the watcher and the service share it.
pub type Shared = Arc<Mutex<History>>;

struct Watch {
    connection: Connection,
    history: Shared,
    reading: Arc<AtomicUsize>,
    finished: bool,
}

/// Follows the selection of the session until the compositor takes the device away. Blocks.
pub fn follow(history: Shared) -> Result<(), String> {
    let connection = Connection::connect_to_env().map_err(|error| error.to_string())?;
    let (globals, mut queue) =
        registry_queue_init::<Watch>(&connection).map_err(|error| error.to_string())?;
    let qh = queue.handle();
    let seat: WlSeat = globals
        .bind(&qh, 1..=1, ())
        .map_err(|error| format!("no seat: {error}"))?;
    let manager = DataControlManagerState::bind(&globals, &qh)
        .map_err(|error| format!("the compositor has no data control: {error}"))?;
    let _device = manager.get_data_device(&qh, &seat);
    let mut watch = Watch {
        connection,
        history,
        reading: Arc::new(AtomicUsize::new(0)),
        finished: false,
    };
    while !watch.finished {
        queue
            .blocking_dispatch(&mut watch)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

impl Watch {
    fn keep_selection(&mut self, offer: DataControlOffer) {
        let mut offered = Vec::new();
        for mime in offer.mime_types() {
            remember(&mut offered, mime);
        }
        let reads = self
            .history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reads();
        let Some(pick) = choose::pick(&offered, reads) else {
            offer.destroy();
            return;
        };
        if !read::may_start(self.reading.load(Ordering::SeqCst)) {
            offer.destroy();
            return;
        }
        let Ok((pipe, write)) = rustix::pipe::pipe() else {
            offer.destroy();
            return;
        };
        offer.receive(pick.mime.clone(), write.as_fd());
        drop(write);
        let _ = self.connection.flush();
        offer.destroy();
        self.reading.fetch_add(1, Ordering::SeqCst);
        let (history, reading) = (self.history.clone(), self.reading.clone());
        thread::spawn(move || {
            if let Ok(bytes) = read::up_to(&pipe, pick.limit, read::WAIT)
                && let Some(content) = capture::content_of(&pick, Zeroizing::new(bytes))
            {
                history
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .offer(content);
            }
            reading.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

impl DataControlDeviceHandler for Watch {
    fn selection(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        offer: Option<DataControlOffer>,
    ) {
        if let Some(offer) = offer {
            self.keep_selection(offer);
        }
    }

    /// The primary selection changes with every text that is selected: not kept.
    fn primary_selection(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        offer: Option<DataControlOffer>,
    ) {
        if let Some(offer) = offer {
            offer.destroy();
        }
    }

    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>) {
        self.finished = true;
    }
}

delegate_data_control!(Watch);

#[cfg(test)]
mod tests;

impl Dispatch<WlRegistry, GlobalListContents> for Watch {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for Watch {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: <WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
