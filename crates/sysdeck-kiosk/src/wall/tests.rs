use super::*;

/// A screen that keeps what it was shown.
struct Fake {
    size: (u32, u32),
    hz: u32,
    shown: Vec<(Vec<u8>, usize, Vec<Rect>)>,
    took: Duration,
    fails: bool,
}

fn fake(width: u32, height: u32, hz: u32) -> Fake {
    Fake {
        size: (width, height),
        hz,
        shown: Vec::new(),
        took: Duration::from_micros(10),
        fails: false,
    }
}

impl Screen for Fake {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn refresh_hz(&self) -> u32 {
        self.hz
    }

    fn present(&mut self, src: &[u8], stride: usize, damage: &[Rect]) -> io::Result<Duration> {
        if self.fails {
            return Err(io::Error::other("the card went"));
        }
        self.shown.push((src.to_vec(), stride, damage.to_vec()));
        Ok(self.took)
    }
}

/// A picture of 4 x 2 where the pixel `(x, y)` has `x + 16 * y` in its first byte.
fn picture() -> Vec<u8> {
    (0..2u8)
        .flat_map(|y| (0..4u8).flat_map(move |x| [x + 16 * y, 0, 0, 255]))
        .collect()
}

fn rect(x: u32, y: u32, w: u32, h: u32) -> Rect {
    Rect { x, y, w, h }
}

/// The first byte of each pixel.
fn firsts(bytes: &[u8]) -> Vec<u8> {
    bytes.chunks(4).map(|pixel| pixel[0]).collect()
}

/// The wall of a screen twice as large as the picture (4 x 2) and one of its size.
fn wall() -> Wall<Fake> {
    Wall::new(vec![fake(8, 4, 60), fake(4, 2, 60)]).unwrap()
}

#[test]
fn no_screen_is_no_wall_and_the_smallest_screen_is_the_size_of_the_picture() {
    assert!(Wall::<Fake>::new(Vec::new()).is_none());
    let wall = Wall::new(vec![fake(8, 4, 60), fake(4, 2, 50), fake(6, 3, 75)]).unwrap();
    assert_eq!(wall.size(), (4, 2));
    assert_eq!(wall.len(), 3);
    assert_eq!(wall.refresh_hz(), 50, "the slowest");
    let one = Wall::new(vec![fake(1280, 800, 60)]).unwrap();
    assert_eq!((one.size(), one.refresh_hz()), ((1280, 800), 60));
}

#[test]
fn a_screen_of_the_size_of_the_picture_is_shown_what_the_client_drew_as_it_was() {
    let mut wall = wall();
    let damage = [rect(1, 1, 2, 1)];
    wall.present(&picture(), 16, &damage).unwrap();
    let (shown, stride, areas) = &wall.screens[1].screen.shown[0];
    assert_eq!((shown, *stride, areas), (&picture(), 16, &damage.to_vec()));
}

#[test]
fn a_larger_screen_is_shown_the_whole_picture_scaled_up_the_first_time() {
    let mut wall = wall();
    wall.present(&picture(), 16, &[rect(0, 0, 1, 1)]).unwrap();
    let (scaled, stride, areas) = &wall.screens[0].screen.shown[0];
    assert_eq!((*stride, areas), (32, &vec![rect(0, 0, 8, 4)]));
    // The pixel `(x, y)` of the screen is the pixel `(x / 2, y / 2)` of the picture.
    let want: Vec<u8> = (0..4u8)
        .flat_map(|y| (0..8u8).map(move |x| x / 2 + 16 * (y / 2)))
        .collect();
    assert_eq!(firsts(scaled), want);
}

#[test]
fn from_then_on_only_what_changed_is_scaled_and_the_rest_is_what_it_was() {
    let mut wall = wall();
    let mut changing = picture();
    wall.present(&changing, 16, &[]).unwrap();
    // The pixel (1, 0) of the picture is the pixels (2..4, 0..2) of the screen.
    changing[4] = 99;
    wall.present(&changing, 16, &[rect(1, 0, 1, 1)]).unwrap();
    let (scaled, _, areas) = &wall.screens[0].screen.shown[1];
    assert_eq!(areas, &vec![rect(2, 0, 2, 2)]);
    let want: Vec<u8> = (0..4u8)
        .flat_map(|y| {
            (0..8u8).map(move |x| match (x / 2, y / 2) {
                (1, 0) => 99,
                (px, py) => px + 16 * py,
            })
        })
        .collect();
    assert_eq!(firsts(scaled), want);
}

#[test]
fn the_time_is_the_sum_of_the_screens_and_a_screen_that_fails_ends_it() {
    let mut wall = wall();
    assert_eq!(
        wall.present(&picture(), 16, &[]).unwrap(),
        Duration::from_micros(20)
    );
    wall.screens[0].screen.fails = true;
    let error = wall.present(&picture(), 16, &[]).unwrap_err();
    assert_eq!(error.to_string(), "the card went");
}

#[test]
fn a_picture_that_is_too_small_for_its_size_is_an_error_and_not_a_panic() {
    let mut wall = wall();
    let error = wall.present(&picture()[..24], 16, &[]).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}
