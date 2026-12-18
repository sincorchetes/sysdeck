use super::{Attribute, Message, Value, tag};
use crate::{error::WireError, limits::*};

/// Writes a message. It enforces the same bounds the decoder does, so what it makes can be read.
pub fn encode(message: &Message) -> Result<Vec<u8>, WireError> {
    if message.groups.len() > MAX_GROUPS {
        return Err(WireError::TooLarge("groups"));
    }
    if message.data.len() > MAX_DOCUMENT_BYTES {
        return Err(WireError::TooLarge("document"));
    }
    let mut out = vec![message.version.0, message.version.1];
    out.extend(message.code.to_be_bytes());
    out.extend(message.request_id.to_be_bytes());
    for group in &message.groups {
        if group.attributes.len() > MAX_ATTRIBUTES_PER_GROUP {
            return Err(WireError::TooLarge("attributes"));
        }
        out.push(group.kind.tag());
        for attribute in &group.attributes {
            put_attribute(&mut out, attribute)?;
        }
    }
    out.push(tag::END_OF_ATTRIBUTES);
    out.extend(&message.data);
    Ok(out)
}

fn put_attribute(out: &mut Vec<u8>, attribute: &Attribute) -> Result<(), WireError> {
    check_name(&attribute.name)?;
    check_values(attribute.values.len())?;
    for (index, value) in attribute.values.iter().enumerate() {
        let name = if index == 0 {
            attribute.name.as_str()
        } else {
            ""
        };
        put_value(out, name, value, 1)?;
    }
    Ok(())
}

fn check_name(name: &str) -> Result<(), WireError> {
    if name.is_empty() || name.len() > MAX_NAME_BYTES {
        return Err(WireError::BadLength("name"));
    }
    Ok(())
}

fn check_values(count: usize) -> Result<(), WireError> {
    match count {
        0 => Err(WireError::Empty("attribute")),
        n if n > MAX_VALUES_PER_ATTRIBUTE => Err(WireError::TooLarge("values")),
        _ => Ok(()),
    }
}

fn put_value(out: &mut Vec<u8>, name: &str, value: &Value, depth: usize) -> Result<(), WireError> {
    if let Value::Collection(members) = value {
        return put_collection(out, name, members, depth);
    }
    let (tag, payload) = scalar(value)?;
    put_entry(out, tag, name, &payload)
}

fn put_collection(
    out: &mut Vec<u8>,
    name: &str,
    members: &[super::Member],
    depth: usize,
) -> Result<(), WireError> {
    if depth > MAX_NESTING {
        return Err(WireError::Nesting);
    }
    if members.len() > MAX_ATTRIBUTES_PER_GROUP {
        return Err(WireError::TooLarge("members"));
    }
    put_entry(out, tag::BEGIN_COLLECTION, name, &[])?;
    for member in members {
        check_name(&member.name)?;
        check_values(member.values.len())?;
        put_entry(out, tag::MEMBER_NAME, "", member.name.as_bytes())?;
        for value in &member.values {
            put_value(out, "", value, depth + 1)?;
        }
    }
    put_entry(out, tag::END_COLLECTION, "", &[])
}

fn put_entry(out: &mut Vec<u8>, tag: u8, name: &str, payload: &[u8]) -> Result<(), WireError> {
    let name_len = u16::try_from(name.len()).map_err(|_| WireError::TooLarge("name"))?;
    let payload_len = u16::try_from(payload.len()).map_err(|_| WireError::TooLarge("value"))?;
    out.push(tag);
    out.extend(name_len.to_be_bytes());
    out.extend(name.as_bytes());
    out.extend(payload_len.to_be_bytes());
    out.extend(payload);
    Ok(())
}

fn scalar(value: &Value) -> Result<(u8, Vec<u8>), WireError> {
    Ok(match value {
        Value::Integer(n) => (tag::INTEGER, n.to_be_bytes().to_vec()),
        Value::Enum(n) => (tag::ENUM, n.to_be_bytes().to_vec()),
        Value::Boolean(b) => (tag::BOOLEAN, vec![u8::from(*b)]),
        Value::String(kind, text) => {
            if text.len() > kind.max_len() {
                return Err(WireError::TooLarge("text"));
            }
            if text.contains('\0') {
                return Err(WireError::BadText("text"));
            }
            (kind.tag(), text.as_bytes().to_vec())
        }
        Value::Octets(bytes) if bytes.len() > MAX_OCTETS_BYTES => {
            return Err(WireError::TooLarge("octets"));
        }
        Value::Octets(bytes) => (tag::OCTETS, bytes.clone()),
        Value::DateTime(bytes) => (tag::DATE_TIME, bytes.to_vec()),
        Value::Resolution {
            cross_feed,
            feed,
            units,
        } => {
            let mut payload = cross_feed.to_be_bytes().to_vec();
            payload.extend(feed.to_be_bytes());
            payload.push(*units);
            (tag::RESOLUTION, payload)
        }
        Value::Range { lower, upper } => {
            let mut payload = lower.to_be_bytes().to_vec();
            payload.extend(upper.to_be_bytes());
            (tag::RANGE, payload)
        }
        Value::OutOfBand(kind) => (out_of_band_tag(*kind), Vec::new()),
        Value::Collection(_) => return Err(WireError::Misplaced("collection")),
    })
}

fn out_of_band_tag(kind: super::OutOfBand) -> u8 {
    match kind {
        super::OutOfBand::Unsupported => tag::UNSUPPORTED,
        super::OutOfBand::Unknown => tag::UNKNOWN,
        super::OutOfBand::NoValue => tag::NO_VALUE,
    }
}
