//! The `org.sysdeck.Processes1` D-Bus object: the processes of the whole machine, for
//! whoever polkit lets see them.

use sysdeck_core::{process_wire::SnapshotDto, wire::ACTION_PROCESSES_LIST_ALL};
use zbus::{fdo, interface, message::Header};

use crate::{
    authorizer::{Authorizer, require},
    processes::ProcessList,
};

pub struct ProcessesService<L, A> {
    list: L,
    authorizer: A,
}

impl<L, A> ProcessesService<L, A> {
    pub fn new(list: L, authorizer: A) -> Self {
        Self { list, authorizer }
    }
}

#[interface(name = "org.sysdeck.Processes1")]
impl<L, A> ProcessesService<L, A>
where
    L: ProcessList + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
{
    /// Every process of the machine, for a caller that polkit lets list them.
    /// `interactive` allows asking the user to authenticate.
    async fn list(
        &self,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<SnapshotDto> {
        require(
            &self.authorizer,
            &header,
            ACTION_PROCESSES_LIST_ALL,
            interactive,
        )
        .await?;
        let snapshot = self
            .list
            .snapshot()
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok(SnapshotDto::from(&snapshot))
    }
}
