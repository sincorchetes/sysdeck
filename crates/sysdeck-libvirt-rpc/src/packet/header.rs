use crate::{
    error::{Error, Result},
    xdr::{Reader, Writer},
};

/// What the packet is. File descriptors travel only in kinds 4 and 5, which are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Call,
    Reply,
    /// A message the daemon sends on its own: an event.
    Event,
    Stream,
}

impl Kind {
    fn from_wire(word: i32) -> Result<Self> {
        match word {
            0 => Ok(Self::Call),
            1 => Ok(Self::Reply),
            2 => Ok(Self::Event),
            3 => Ok(Self::Stream),
            4 | 5 => Err(Error::FileDescriptors),
            other => Err(Error::UnknownKind(other)),
        }
    }

    fn to_wire(self) -> i32 {
        match self {
            Self::Call => 0,
            Self::Reply => 1,
            Self::Event => 2,
            Self::Stream => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// The payload is an error, not the result.
    Error,
    /// A stream has more packets to come.
    Continue,
}

impl Status {
    fn from_wire(word: i32) -> Result<Self> {
        match word {
            0 => Ok(Self::Ok),
            1 => Ok(Self::Error),
            2 => Ok(Self::Continue),
            other => Err(Error::UnknownStatus(other)),
        }
    }

    fn to_wire(self) -> i32 {
        match self {
            Self::Ok => 0,
            Self::Error => 1,
            Self::Continue => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub program: u32,
    pub version: u32,
    pub procedure: i32,
    pub kind: Kind,
    /// Matches a reply to its call.
    pub serial: u32,
    pub status: Status,
}

impl Header {
    pub(super) fn read(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            program: reader.u32()?,
            version: reader.u32()?,
            procedure: reader.i32()?,
            kind: Kind::from_wire(reader.i32()?)?,
            serial: reader.u32()?,
            status: Status::from_wire(reader.i32()?)?,
        })
    }

    pub(super) fn write(&self, out: &mut Writer) {
        out.u32(self.program)
            .u32(self.version)
            .i32(self.procedure)
            .i32(self.kind.to_wire())
            .u32(self.serial)
            .i32(self.status.to_wire());
    }
}
