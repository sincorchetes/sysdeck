//! `remote_typed_param`: a name and a value of one of seven types, as the bulk stats give them.
//! The count, the names and the texts are bounded before they are read.

use crate::{
    error::{Error, Result},
    xdr::Reader,
};

/// More than any answer has: a counter for each disk and each card of a domain.
pub const MAX_PARAMS: usize = 4096;
const MAX_FIELD_BYTES: usize = 256;
const MAX_TEXT_BYTES: usize = 1024;
/// The least a parameter takes: the length of the field, the type and one word.
const LEAST_BYTES: usize = 4 + 4 + 4;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i32),
    UInt(u32),
    LLong(i64),
    ULLong(u64),
    Double(f64),
    Bool(bool),
    Text(String),
}

impl Value {
    /// A whole number that is not negative, of any width; nothing else is one.
    pub fn unsigned(&self) -> Option<u64> {
        match *self {
            Self::UInt(n) => Some(u64::from(n)),
            Self::ULLong(n) => Some(n),
            Self::Int(n) => u64::try_from(n).ok(),
            Self::LLong(n) => u64::try_from(n).ok(),
            Self::Double(_) | Self::Bool(_) | Self::Text(_) => None,
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        match reader.i32()? {
            1 => Ok(Self::Int(reader.i32()?)),
            2 => Ok(Self::UInt(reader.u32()?)),
            3 => Ok(Self::LLong(reader.i64()?)),
            4 => Ok(Self::ULLong(reader.u64()?)),
            5 => Ok(Self::Double(reader.f64()?)),
            6 => Ok(Self::Bool(reader.bool()?)),
            7 => Ok(Self::Text(
                reader.string("parameter text", MAX_TEXT_BYTES)?.to_owned(),
            )),
            other => Err(Error::UnknownType(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub field: String,
    pub value: Value,
}

/// The parameters of one record, at most `MAX_PARAMS`.
pub fn read_list(reader: &mut Reader<'_>) -> Result<Vec<Param>> {
    let count = reader.count("parameters", MAX_PARAMS, LEAST_BYTES)?;
    (0..count)
        .map(|_| {
            Ok(Param {
                field: reader.string("parameter name", MAX_FIELD_BYTES)?.to_owned(),
                value: Value::read(reader)?,
            })
        })
        .collect()
}

/// The first parameter called `field`.
pub fn find<'a>(params: &'a [Param], field: &str) -> Option<&'a Value> {
    params.iter().find(|p| p.field == field).map(|p| &p.value)
}

#[cfg(test)]
mod tests;
