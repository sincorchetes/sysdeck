use super::{Channel, Connection};
use crate::{
    client_error::ClientError,
    protocol::{MAX_AUTH_TYPES, procedure},
    xdr::Reader,
};

const NONE: i32 = 0;
const POLKIT: i32 = 2;

impl<C: Channel> Connection<C> {
    /// Asks which authentication the daemon wants and does it: none, or polkit, which the daemon
    /// decides about the user at the other end of the socket. Anything else is refused, and no
    /// other mechanism is negotiated.
    pub(super) fn authenticate(&mut self) -> Result<(), ClientError> {
        let listed = self.call(procedure::AUTH_LIST, &[])?;
        let mut reader = Reader::new(&listed);
        let count = reader.count("auth types", MAX_AUTH_TYPES, 4)?;
        let types = (0..count)
            .map(|_| reader.i32())
            .collect::<Result<Vec<_>, _>>()?;
        reader.finish()?;
        if types.contains(&NONE) {
            Ok(())
        } else if types.contains(&POLKIT) {
            let answer = self.call(procedure::AUTH_POLKIT, &[])?;
            let mut reader = Reader::new(&answer);
            reader.u32()?;
            Ok(reader.finish()?)
        } else {
            Err(ClientError::UnsupportedAuth(types))
        }
    }
}
