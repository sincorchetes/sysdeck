use std::io::Cursor;

use super::*;

const XRGB: u32 = 0x3452_3258;

fn header(width: u32, height: u32) -> Header {
    Header::new(7, (width, height), XRGB).unwrap()
}

#[test]
fn a_command_comes_back_as_it_went() {
    for command in [Command::Want(0), Command::Want(u32::MAX), Command::Drop(42)] {
        assert_eq!(Command::parse(&command.to_bytes()), Ok(command));
    }
}

#[test]
fn a_command_out_of_step_or_unknown_is_refused() {
    let mut bytes = Command::Want(1).to_bytes();
    bytes[0] ^= 1;
    assert_eq!(Command::parse(&bytes), Err(Fault::OutOfStep));
    let mut bytes = Command::Want(1).to_bytes();
    bytes[4] = 9;
    assert_eq!(Command::parse(&bytes), Err(Fault::UnknownCommand));
}

#[test]
fn a_header_comes_back_as_it_went() {
    let header = header(1920, 1080);
    assert_eq!(Header::parse(&header.to_bytes()), Ok(header));
    assert_eq!(header.stride, 7680);
    assert_eq!(header.byte_count(), 7680 * 1080);
}

#[test]
fn a_size_that_cannot_be_right_is_refused_before_anything_is_allocated() {
    assert!(Header::new(1, (0, 10), XRGB).is_none());
    assert!(Header::new(1, (10, 0), XRGB).is_none());
    assert!(Header::new(1, (MOST_SIDE + 1, 10), XRGB).is_none());
    // Both sides at the most are more than the most bytes.
    assert!(Header::new(1, (MOST_SIDE, MOST_SIDE), XRGB).is_none());
    assert!(Header::new(1, (7680, 4320), XRGB).is_some());
    let mut bytes = header(10, 10).to_bytes();
    // A row that is not the width of the picture.
    bytes[20..24].copy_from_slice(&41u32.to_le_bytes());
    assert_eq!(Header::parse(&bytes), Err(Fault::BadSize));
}

#[test]
fn a_header_out_of_step_is_refused() {
    let mut bytes = header(10, 10).to_bytes();
    bytes[3] = 0;
    assert_eq!(Header::parse(&bytes), Err(Fault::OutOfStep));
}

#[test]
fn a_picture_goes_through_a_stream_with_its_pixels() {
    let header = header(3, 2);
    let pixels: Vec<u8> = (0..header.byte_count() as u8).collect();
    let mut wire = Vec::new();
    write_picture(&mut wire, &header, &pixels).unwrap();
    write_picture(&mut wire, &header, &pixels).unwrap();
    let mut stream = Cursor::new(wire);
    for _ in 0..2 {
        assert_eq!(
            read_picture(&mut stream).unwrap(),
            Some((header, pixels.clone()))
        );
    }
    assert_eq!(read_picture(&mut stream).unwrap(), None);
}

#[test]
fn pixels_of_another_length_than_the_header_says_are_not_written() {
    let mut wire = Vec::new();
    let error = write_picture(&mut wire, &header(3, 2), &[0; 5]).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(wire.is_empty());
}

#[test]
fn a_picture_cut_short_is_an_error_and_a_closed_stream_is_not() {
    let header = header(3, 2);
    let mut wire = Vec::new();
    write_picture(&mut wire, &header, &vec![1; header.byte_count()]).unwrap();
    wire.truncate(wire.len() - 1);
    let error = read_picture(&mut Cursor::new(wire)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    let mut half = Command::Want(3).to_bytes().to_vec();
    half.truncate(4);
    let error = read_command(&mut Cursor::new(half)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    assert_eq!(read_command(&mut Cursor::new(Vec::new())).unwrap(), None);
}

#[test]
fn commands_are_read_in_order() {
    let mut wire = Vec::new();
    wire.extend(Command::Want(1).to_bytes());
    wire.extend(Command::Drop(1).to_bytes());
    let mut stream = Cursor::new(wire);
    assert_eq!(read_command(&mut stream).unwrap(), Some(Command::Want(1)));
    assert_eq!(read_command(&mut stream).unwrap(), Some(Command::Drop(1)));
    assert_eq!(read_command(&mut stream).unwrap(), None);
}

#[test]
fn each_fault_says_something_of_its_own() {
    let says: Vec<String> = [Fault::OutOfStep, Fault::UnknownCommand, Fault::BadSize]
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(says.iter().all(|text| !text.is_empty()));
    assert_ne!(says[0], says[1]);
    assert_ne!(says[1], says[2]);
}

/// A reader that is interrupted once before it gives anything, and then fails or ends.
struct Interrupted<R> {
    inner: R,
    interrupted: bool,
    then: Option<io::ErrorKind>,
}

impl<R: Read> Read for Interrupted<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if !self.interrupted {
            self.interrupted = true;
            return Err(io::ErrorKind::Interrupted.into());
        }
        match self.then {
            Some(kind) => Err(kind.into()),
            None => self.inner.read(into),
        }
    }
}

#[test]
fn a_read_that_was_interrupted_is_tried_again() {
    let wire = Command::Want(5).to_bytes().to_vec();
    let mut stream = Interrupted {
        inner: Cursor::new(wire),
        interrupted: false,
        then: None,
    };
    assert_eq!(read_command(&mut stream).unwrap(), Some(Command::Want(5)));
}

#[test]
fn any_other_error_of_a_read_is_an_error() {
    let mut stream = Interrupted {
        inner: Cursor::new(Vec::new()),
        interrupted: true,
        then: Some(io::ErrorKind::PermissionDenied),
    };
    let error = read_command(&mut stream).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}
