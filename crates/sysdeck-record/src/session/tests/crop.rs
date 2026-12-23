use super::*;

fn crop(x: u32, y: u32, width: u32, height: u32) -> Crop {
    Crop {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_part_of_the_screen_is_a_video_of_the_size_of_the_part() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("part");
    let stop = after(1.0);
    let mut settings = settings(&folder.0, &stop);
    settings.crop = Some(crop(16, 8, 32, 16));
    let file = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    let (codec, width, height, _) = probe(&file).expect("a video");
    assert_eq!((codec.as_str(), width, height), ("h264", 32, 16));
}

#[test]
fn a_part_outside_the_screen_is_an_error_and_records_nothing() {
    let folder = Folder::new("outside");
    let never = || false;
    for outside in [crop(40, 0, 32, 16), crop(0, 20, 16, 16), crop(0, 0, 0, 5)] {
        let mut settings = settings(&folder.0, &never);
        settings.crop = Some(outside);
        let result = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now());
        assert!(result.is_err(), "{outside:?}");
    }
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}
