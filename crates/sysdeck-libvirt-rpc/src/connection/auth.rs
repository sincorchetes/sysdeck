use super::{Channel, Connection};
use crate::{
    client_error::ClientError,
    protocol::{MAX_AUTH_TYPES, procedure},
    xdr::Reader,
};

const NONE: i32 = 0;
const POLKIT: i32 = 2;
/// How many budgets of a call the authentication of polkit may take: 120 s for the usual 10.
const INTERACTIVE_FACTOR: u32 = 12;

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
            // libvirtd asks polkit, which may ask the person (the agent of the terminal asks for
            // the password of an administrator): that is given the time a person needs.
            let patience = self.budget.saturating_mul(INTERACTIVE_FACTOR);
            let answer = self.call_within(patience, procedure::AUTH_POLKIT, &[])?;
            let mut reader = Reader::new(&answer);
            reader.u32()?;
            Ok(reader.finish()?)
        } else {
            Err(ClientError::UnsupportedAuth(types))
        }
    }
}
