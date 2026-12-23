use super::*;

fn screen_named(name: &str) -> sysdeck_capture::Screen {
    sysdeck_capture::Screen {
        name: name.to_owned(),
        position: (0, 0),
        size: (1, 1),
    }
}

#[test]
fn the_screen_that_was_named_is_the_one_and_otherwise_the_first() {
    let screens = [
        screen_named("DP-1"),
        screen_named("HDMI-A-1"),
        screen_named("eDP-1"),
    ];
    assert_eq!(pick_screen(&screens, Some("eDP-1")), 2);
    assert_eq!(pick_screen(&screens, Some("HDMI-A-1")), 1);
    assert_eq!(pick_screen(&screens, Some("DP-1")), 0);
    assert_eq!(pick_screen(&screens, Some("nowhere")), 0);
    assert_eq!(pick_screen(&screens, None), 0);
    assert_eq!(pick_screen(&[], Some("DP-1")), 0);
}

#[test]
fn a_screen_that_changes_its_size_goes_on_in_the_size_the_video_has() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("resized");
    let never = || false;
    let changing: Source = Box::new(|feeding: Feeding| {
        let _ = feeding.spec.send(Ok(spec(64, 32)));
        for (width, height) in [(64u32, 32u32), (48, 40), (80, 20)] {
            let picture = Picture {
                width,
                height,
                format: XRGB8888,
                stride: width * 4,
                pixels: vec![120; (width * 4 * height) as usize],
            };
            *feeding.slot.lock().unwrap() = Some(picture);
            thread::sleep(Duration::from_millis(400));
        }
        feeding.stop.store(true, Ordering::Relaxed);
    });
    let file = record(
        changing,
        &settings(&folder.0, &never),
        &ZonedDateTime::now(),
    )
    .unwrap();
    let (_, width, height, seconds) = probe(&file).expect("a video");
    assert_eq!((width, height), (64, 32));
    assert!(seconds > 0.8, "{seconds} seconds");
}

#[test]
fn a_recording_that_is_paused_leaves_out_the_pause_and_is_one_video() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("paused");
    let started = Instant::now();
    // Recording for the first second, paused for two, recording again for a second more.
    let stop = move || started.elapsed().as_secs_f64() >= 4.2;
    let paused = move || (1.0..3.2).contains(&started.elapsed().as_secs_f64());
    let settings = Settings {
        paused: &paused,
        ..settings(&folder.0, &stop)
    };
    let file = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    let (_, width, height, seconds) = probe(&file).expect("a video");
    assert_eq!((width, height), (64, 32));
    // About two seconds of recording in four of waiting: not the time of the pause.
    assert!((1.3..3.0).contains(&seconds), "{seconds} seconds");
    let left: Vec<_> = fs::read_dir(&folder.0).unwrap().collect();
    assert_eq!(left.len(), 1, "{left:?}");
}

#[test]
fn a_recording_stopped_while_it_is_paused_keeps_what_was_recorded() {
    if !is_there("ffmpeg") || !is_there("ffprobe") {
        return eprintln!("no ffmpeg here: not tried");
    }
    let folder = Folder::new("stopped-paused");
    let started = Instant::now();
    let stop = move || started.elapsed().as_secs_f64() >= 2.5;
    let paused = move || started.elapsed().as_secs_f64() >= 1.0;
    let settings = Settings {
        paused: &paused,
        ..settings(&folder.0, &stop)
    };
    let file = record(gradient(spec(64, 32)), &settings, &ZonedDateTime::now()).unwrap();
    let (_, _, _, seconds) = probe(&file).expect("a video");
    assert!((0.5..1.8).contains(&seconds), "{seconds} seconds");
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
}
