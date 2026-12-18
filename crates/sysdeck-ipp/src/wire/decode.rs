use super::{Attribute, Group, GroupKind, Member, Message, OutOfBand, StringKind, Value, tag};
use crate::{error::WireError, limits::*};

/// Reads a message. Every count and length is checked against the bytes that are left and
/// against its limit before anything is allocated; no input makes it panic.
pub fn decode(bytes: &[u8]) -> Result<Message, WireError> {
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(WireError::TooLarge("message"));
    }
    let mut reader = Reader { bytes, pos: 0 };
    let (major, minor) = (reader.u8()?, reader.u8()?);
    if !matches!(major, 1 | 2) {
        return Err(WireError::BadVersion(major, minor));
    }
    let code = u16::from_be_bytes(reader.array()?);
    let request_id = u32::from_be_bytes(reader.array()?);
    let mut groups: Vec<Group> = Vec::new();
    loop {
        match reader.u8()? {
            tag::END_OF_ATTRIBUTES => break,
            t if t >= 0x10 => {
                let group = groups
                    .last_mut()
                    .ok_or(WireError::Misplaced("value before any group"))?;
                read_into(&mut reader, t, group)?;
            }
            t => {
                let kind = GroupKind::from_tag(t).ok_or(WireError::BadTag(t))?;
                if groups.len() >= MAX_GROUPS {
                    return Err(WireError::TooLarge("groups"));
                }
                groups.push(Group {
                    kind,
                    attributes: Vec::new(),
                });
            }
        }
    }
    let data = reader.bytes[reader.pos..].to_vec();
    Ok(Message {
        version: (major, minor),
        code,
        request_id,
        groups,
        data,
    })
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let end = self.pos.checked_add(len).ok_or(WireError::Truncated)?;
        let slice = self.bytes.get(self.pos..end).ok_or(WireError::Truncated)?;
        self.pos = end;
        Ok(slice)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        self.take(N)?.try_into().map_err(|_| WireError::Truncated)
    }

    fn u8(&mut self) -> Result<u8, WireError> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<usize, WireError> {
        Ok(usize::from(u16::from_be_bytes(self.array()?)))
    }

    fn peek(&self) -> Result<u8, WireError> {
        self.bytes
            .get(self.pos)
            .copied()
            .ok_or(WireError::Truncated)
    }

    /// A name and a value, each with its length in front.
    fn entry(&mut self) -> Result<(&'a [u8], &'a [u8]), WireError> {
        let name_len = self.u16()?;
        let name = self.take(name_len)?;
        let value_len = self.u16()?;
        Ok((name, self.take(value_len)?))
    }
}

/// An attribute with a name starts one; one with no name is one more value of the last.
fn read_into(reader: &mut Reader, tag: u8, group: &mut Group) -> Result<(), WireError> {
    let (name, payload) = reader.entry()?;
    let value = value(reader, tag, payload, 1)?;
    if name.is_empty() {
        let last = group
            .attributes
            .last_mut()
            .ok_or(WireError::Misplaced("additional value"))?;
        if last.values.len() >= MAX_VALUES_PER_ATTRIBUTE {
            return Err(WireError::TooLarge("values"));
        }
        last.values.push(value);
    } else {
        if group.attributes.len() >= MAX_ATTRIBUTES_PER_GROUP {
            return Err(WireError::TooLarge("attributes"));
        }
        group.attributes.push(Attribute {
            name: keyword(name)?,
            values: vec![value],
        });
    }
    Ok(())
}

fn keyword(bytes: &[u8]) -> Result<String, WireError> {
    if bytes.len() > MAX_NAME_BYTES {
        return Err(WireError::TooLarge("name"));
    }
    if !bytes.iter().all(u8::is_ascii_graphic) {
        return Err(WireError::BadText("name"));
    }
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

fn value(reader: &mut Reader, tag: u8, payload: &[u8], depth: usize) -> Result<Value, WireError> {
    match tag {
        tag::INTEGER => Ok(Value::Integer(i32::from_be_bytes(exact(
            payload, "integer",
        )?))),
        tag::ENUM => Ok(Value::Enum(i32::from_be_bytes(exact(payload, "enum")?))),
        tag::BOOLEAN => match exact::<1>(payload, "boolean")? {
            [0] => Ok(Value::Boolean(false)),
            [1] => Ok(Value::Boolean(true)),
            _ => Err(WireError::BadLength("boolean")),
        },
        tag::OCTETS if payload.len() <= MAX_OCTETS_BYTES => Ok(Value::Octets(payload.to_vec())),
        tag::OCTETS => Err(WireError::TooLarge("octets")),
        tag::DATE_TIME => Ok(Value::DateTime(exact(payload, "date")?)),
        tag::RESOLUTION => resolution(payload),
        tag::RANGE => {
            let [a, b, c, d, e, f, g, h] = exact(payload, "range")?;
            Ok(Value::Range {
                lower: i32::from_be_bytes([a, b, c, d]),
                upper: i32::from_be_bytes([e, f, g, h]),
            })
        }
        tag::UNSUPPORTED => out_of_band(payload, OutOfBand::Unsupported),
        tag::UNKNOWN => out_of_band(payload, OutOfBand::Unknown),
        tag::NO_VALUE => out_of_band(payload, OutOfBand::NoValue),
        tag::BEGIN_COLLECTION if payload.is_empty() => collection(reader, depth),
        tag::BEGIN_COLLECTION => Err(WireError::BadLength("collection")),
        tag::TEXT_WITH_LANGUAGE => with_language(payload, StringKind::Text),
        tag::NAME_WITH_LANGUAGE => with_language(payload, StringKind::Name),
        other => string(
            StringKind::from_tag(other).ok_or(WireError::BadTag(other))?,
            payload,
        ),
    }
}

fn exact<const N: usize>(payload: &[u8], what: &'static str) -> Result<[u8; N], WireError> {
    payload.try_into().map_err(|_| WireError::BadLength(what))
}

fn resolution(payload: &[u8]) -> Result<Value, WireError> {
    let bytes: [u8; 9] = exact(payload, "resolution")?;
    let (cross, rest) = bytes.split_at(4);
    let (feed, units) = rest.split_at(4);
    Ok(Value::Resolution {
        cross_feed: i32::from_be_bytes(exact(cross, "resolution")?),
        feed: i32::from_be_bytes(exact(feed, "resolution")?),
        units: units[0],
    })
}

fn out_of_band(payload: &[u8], kind: OutOfBand) -> Result<Value, WireError> {
    if payload.is_empty() {
        Ok(Value::OutOfBand(kind))
    } else {
        Err(WireError::BadLength("out-of-band"))
    }
}

fn string(kind: StringKind, payload: &[u8]) -> Result<Value, WireError> {
    if payload.len() > kind.max_len() {
        return Err(WireError::TooLarge("text"));
    }
    let text = std::str::from_utf8(payload).map_err(|_| WireError::BadText("text"))?;
    if text.contains('\0') {
        return Err(WireError::BadText("text"));
    }
    Ok(Value::String(kind, text.to_owned()))
}

/// `textWithLanguage` and `nameWithLanguage`: the language is read and dropped.
fn with_language(payload: &[u8], kind: StringKind) -> Result<Value, WireError> {
    let mut inner = Reader {
        bytes: payload,
        pos: 0,
    };
    let language_len = inner.u16()?;
    let language = inner.take(language_len)?;
    let text_len = inner.u16()?;
    let text = inner.take(text_len)?;
    if inner.pos != payload.len() {
        return Err(WireError::BadLength("text with language"));
    }
    if language.len() > MAX_NAME_BYTES || !language.iter().all(u8::is_ascii_graphic) {
        return Err(WireError::BadText("language"));
    }
    string(kind, text)
}

fn collection(reader: &mut Reader, depth: usize) -> Result<Value, WireError> {
    if depth > MAX_NESTING {
        return Err(WireError::Nesting);
    }
    let mut members = Vec::new();
    loop {
        let t = reader.u8()?;
        let (name, payload) = reader.entry()?;
        if !name.is_empty() {
            return Err(WireError::Misplaced("name inside a collection"));
        }
        match t {
            tag::END_COLLECTION if payload.is_empty() => return Ok(Value::Collection(members)),
            tag::END_COLLECTION => return Err(WireError::BadLength("end of collection")),
            tag::MEMBER_NAME => {
                if members.len() >= MAX_ATTRIBUTES_PER_GROUP {
                    return Err(WireError::TooLarge("members"));
                }
                let name = keyword(payload)?;
                members.push(Member {
                    name,
                    values: member_values(reader, depth)?,
                });
            }
            other => return Err(WireError::BadTag(other)),
        }
    }
}

fn member_values(reader: &mut Reader, depth: usize) -> Result<Vec<Value>, WireError> {
    let mut values = Vec::new();
    while !matches!(reader.peek()?, tag::MEMBER_NAME | tag::END_COLLECTION) {
        if values.len() >= MAX_VALUES_PER_ATTRIBUTE {
            return Err(WireError::TooLarge("values"));
        }
        let t = reader.u8()?;
        let (name, payload) = reader.entry()?;
        if !name.is_empty() {
            return Err(WireError::Misplaced("name inside a collection"));
        }
        values.push(value(reader, t, payload, depth + 1)?);
    }
    if values.is_empty() {
        return Err(WireError::Empty("member"));
    }
    Ok(values)
}
