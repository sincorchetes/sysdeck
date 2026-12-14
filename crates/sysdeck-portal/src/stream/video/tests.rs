use pipewire::spa::param::video::VideoInfoRaw;
use pipewire::spa::pod::Pod;

use super::*;

fn spec(format: u32) -> Spec {
    Spec {
        width: 1920,
        height: 1080,
        format,
        stride: 7680,
    }
}

#[test]
fn the_formats_of_the_card_are_the_bytes_of_spa_the_other_way_around() {
    assert_eq!(video_format(XRGB8888), Some(VideoFormat::BGRx));
    assert_eq!(video_format(ARGB8888), Some(VideoFormat::BGRA));
    assert_eq!(video_format(XBGR8888), Some(VideoFormat::RGBx));
    assert_eq!(video_format(ABGR8888), Some(VideoFormat::RGBA));
    assert_eq!(video_format(0x1234), None);
}

#[test]
fn the_format_says_what_the_pictures_are_and_a_rate_that_is_not_fixed() {
    let bytes = format_param(&spec(XRGB8888)).unwrap();
    let pod = Pod::from_bytes(&bytes).unwrap();
    let mut info = VideoInfoRaw::new();
    info.parse(pod).unwrap();
    assert_eq!(info.format(), VideoFormat::BGRx);
    assert_eq!(info.size().width, 1920);
    assert_eq!(info.size().height, 1080);
    assert_eq!(info.framerate().num, 0);
    // The most is a range, so a program that wants fewer a second still agrees with it.
    let most = pod
        .as_object()
        .unwrap()
        .find_prop(pipewire::spa::utils::Id(sys::SPA_FORMAT_VIDEO_maxFramerate))
        .unwrap();
    assert!(most.value().is_choice());
}

#[test]
fn a_format_with_no_name_in_spa_is_not_offered() {
    assert!(format_param(&spec(0x1234)).is_none());
}

/// The flags a property of a pod is a choice of: the number that is its default.
fn flags_of(bytes: &[u8], key: u32) -> i32 {
    use pipewire::spa::pod::deserialize::PodDeserializer;
    use pipewire::spa::pod::{ChoiceValue, Value};
    use pipewire::spa::utils::{Choice, ChoiceEnum};
    let (_, value) = PodDeserializer::deserialize_from::<Value>(bytes).unwrap();
    let Value::Object(object) = value else {
        panic!("not an object");
    };
    let property = object.properties.iter().find(|p| p.key == key).unwrap();
    match &property.value {
        Value::Choice(ChoiceValue::Int(Choice(_, ChoiceEnum::Flags { default, .. }))) => *default,
        other => panic!("not a choice of flags: {other:?}"),
    }
}

#[test]
fn the_buffers_are_one_block_of_the_size_of_the_rows() {
    let bytes = buffers_param(&spec(XRGB8888)).unwrap();
    let pod = Pod::from_bytes(&bytes).unwrap();
    let object = pod.as_object().unwrap();
    let int = |key| {
        object
            .find_prop(pipewire::spa::utils::Id(key))
            .and_then(|prop| prop.value().get_int().ok())
    };
    assert_eq!(int(sys::SPA_PARAM_BUFFERS_blocks), Some(1));
    assert_eq!(int(sys::SPA_PARAM_BUFFERS_size), Some(7680 * 1080));
    assert_eq!(int(sys::SPA_PARAM_BUFFERS_stride), Some(7680));
    let kinds = flags_of(&bytes, sys::SPA_PARAM_BUFFERS_dataType);
    assert_ne!(kinds & (1 << sys::SPA_DATA_MemFd), 0);
    assert_ne!(kinds & (1 << sys::SPA_DATA_MemPtr), 0);
    // Not the buffers of the card.
    assert_eq!(kinds & (1 << sys::SPA_DATA_DmaBuf), 0);
}

#[test]
fn buffers_too_big_to_say_are_not_offered() {
    let huge = Spec {
        width: 1,
        height: u32::MAX,
        format: XRGB8888,
        stride: u32::MAX,
    };
    assert!(buffers_param(&huge).is_none());
}

#[test]
fn a_picture_is_copied_up_to_what_the_buffer_holds() {
    let pixels = [1u8, 2, 3, 4, 5, 6];
    let mut big = [0u8; 8];
    assert_eq!(copy_into(&mut big, &pixels), 6);
    assert_eq!(big, [1, 2, 3, 4, 5, 6, 0, 0]);
    let mut small = [0u8; 4];
    assert_eq!(copy_into(&mut small, &pixels), 4);
    assert_eq!(small, [1, 2, 3, 4]);
    assert_eq!(copy_into(&mut [], &pixels), 0);
}
