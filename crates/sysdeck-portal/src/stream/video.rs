//! What the stream says of its pictures to the programs that read it: the format of each
//! pixel, the size, and how the buffers they are read from are laid out. Pure: bytes of
//! `spa` pods, nothing is connected here.

use pipewire::spa::param::video::VideoFormat;
use pipewire::spa::pod::serialize::PodSerializer;
use pipewire::spa::pod::{Object, Property, PropertyFlags, Value};
use pipewire::spa::sys;
use pipewire::spa::utils::{Choice, ChoiceEnum, ChoiceFlags, Fraction, Id, Rectangle};

use sysdeck_capture::{ABGR8888, ARGB8888, Spec, XBGR8888, XRGB8888};

/// The fewest and most buffers the programs may ask the stream to have.
const FEWEST: i32 = 2;
const MOST: i32 = 8;
const FIRST: i32 = 4;
/// The most pictures a second: a screen does not change more often than it is drawn.
const MOST_RATE: u32 = 144;

/// The format of `spa` that is the same bytes as a `fourcc` code of the card, if there is one.
/// The names of `spa` say the order of the bytes in memory; those of the card, of the number
/// they make, so they read the other way around.
pub fn video_format(fourcc: u32) -> Option<VideoFormat> {
    match fourcc {
        XRGB8888 => Some(VideoFormat::BGRx),
        ARGB8888 => Some(VideoFormat::BGRA),
        XBGR8888 => Some(VideoFormat::RGBx),
        ABGR8888 => Some(VideoFormat::RGBA),
        _ => None,
    }
}

/// The only format offered: the one the pictures already are in, so that nothing is converted.
pub fn format_param(spec: &Spec) -> Option<Vec<u8>> {
    let format = video_format(spec.format)?;
    let property = |key, value| Property {
        key,
        flags: PropertyFlags::empty(),
        value,
    };
    serialize(Object {
        type_: sys::SPA_TYPE_OBJECT_Format,
        id: sys::SPA_PARAM_EnumFormat,
        properties: vec![
            property(
                sys::SPA_FORMAT_mediaType,
                Value::Id(Id(sys::SPA_MEDIA_TYPE_video)),
            ),
            property(
                sys::SPA_FORMAT_mediaSubtype,
                Value::Id(Id(sys::SPA_MEDIA_SUBTYPE_raw)),
            ),
            property(sys::SPA_FORMAT_VIDEO_format, Value::Id(Id(format.as_raw()))),
            property(
                sys::SPA_FORMAT_VIDEO_size,
                Value::Rectangle(Rectangle {
                    width: spec.width,
                    height: spec.height,
                }),
            ),
            // A rate of zero says it is not fixed: a picture comes when the screen changed.
            property(
                sys::SPA_FORMAT_VIDEO_framerate,
                Value::Fraction(Fraction { num: 0, denom: 1 }),
            ),
            // A range, not one value: a program that asks for fewer pictures a second than
            // the most still finds a rate both agree on, and the format is not refused.
            property(
                sys::SPA_FORMAT_VIDEO_maxFramerate,
                Value::Choice(pipewire::spa::pod::ChoiceValue::Fraction(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Range {
                        default: Fraction {
                            num: MOST_RATE,
                            denom: 1,
                        },
                        min: Fraction { num: 1, denom: 1 },
                        max: Fraction {
                            num: MOST_RATE,
                            denom: 1,
                        },
                    },
                ))),
            ),
        ],
    })
}

/// How the buffers are laid out: one block of `stride` bytes for each row, in memory that can
/// be mapped. The card's own buffers are not handed over: that needs `unsafe`.
pub fn buffers_param(spec: &Spec) -> Option<Vec<u8>> {
    let size = i32::try_from(u64::from(spec.stride).checked_mul(u64::from(spec.height))?).ok()?;
    let stride = i32::try_from(spec.stride).ok()?;
    let kinds = (1i32 << sys::SPA_DATA_MemFd) | (1i32 << sys::SPA_DATA_MemPtr);
    let property = |key, value| Property {
        key,
        flags: PropertyFlags::empty(),
        value,
    };
    let count = Choice(
        ChoiceFlags::empty(),
        ChoiceEnum::Range {
            default: FIRST,
            min: FEWEST,
            max: MOST,
        },
    );
    serialize(Object {
        type_: sys::SPA_TYPE_OBJECT_ParamBuffers,
        id: sys::SPA_PARAM_Buffers,
        properties: vec![
            property(
                sys::SPA_PARAM_BUFFERS_buffers,
                Value::Choice(pipewire::spa::pod::ChoiceValue::Int(count)),
            ),
            property(sys::SPA_PARAM_BUFFERS_blocks, Value::Int(1)),
            property(sys::SPA_PARAM_BUFFERS_size, Value::Int(size)),
            property(sys::SPA_PARAM_BUFFERS_stride, Value::Int(stride)),
            // A choice of flags, not a fixed number: a program that asks for a fixed one (OBS
            // says `MemPtr`, `MemFd` and `DmaBuf` as one number) is only matched with flags.
            property(
                sys::SPA_PARAM_BUFFERS_dataType,
                Value::Choice(pipewire::spa::pod::ChoiceValue::Int(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Flags {
                        default: kinds,
                        flags: Vec::new(),
                    },
                ))),
            ),
        ],
    })
}

fn serialize(object: Object) -> Option<Vec<u8>> {
    let written =
        PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(object));
    Some(written.ok()?.0.into_inner())
}

/// Copies as much of a picture as the buffer holds, and says how many bytes that is.
pub fn copy_into(buffer: &mut [u8], pixels: &[u8]) -> usize {
    let count = buffer.len().min(pixels.len());
    if let (Some(to), Some(from)) = (buffer.get_mut(..count), pixels.get(..count)) {
        to.copy_from_slice(from);
    }
    count
}

#[cfg(test)]
mod tests;
