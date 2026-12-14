use std::io::Read;
use std::os::fd::OwnedFd;

use sysdeck_pixels::{COMMAND_LEN, Command, write_picture};

use super::*;

const XRGB: u32 = 0x3452_3258;

fn picture(buffer: u32, fill: u8) -> (Header, Vec<u8>) {
    let header = Header::new(buffer, (4, 2), XRGB).unwrap();
    (header, vec![fill; header.byte_count()])
}

fn channel() -> (PixelChannel, UnixStream) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    (PixelChannel::new(ours).unwrap(), theirs)
}

#[test]
fn what_is_wanted_goes_to_the_compositor_and_can_be_given_up() {
    let (channel, mut compositor) = channel();
    channel.want(7).unwrap();
    channel.forget(7);
    let mut bytes = [0; COMMAND_LEN];
    compositor.read_exact(&mut bytes).unwrap();
    assert_eq!(Command::parse(&bytes), Ok(Command::Want(7)));
    compositor.read_exact(&mut bytes).unwrap();
    assert_eq!(Command::parse(&bytes), Ok(Command::Drop(7)));
}

#[test]
fn the_picture_of_a_buffer_is_waited_for_and_comes_with_its_pixels() {
    let (channel, mut compositor) = channel();
    let (header, pixels) = picture(3, 9);
    write_picture(&mut compositor, &header, &pixels).unwrap();
    let never = AtomicBool::new(false);
    match channel.take(3, &never).unwrap() {
        Waited::Picture(got, bytes) => assert_eq!((got, bytes), (header, pixels)),
        Waited::Stopped => panic!("stopped"),
    }
}

#[test]
fn a_picture_of_another_buffer_is_kept_for_whoever_asks_for_it() {
    let (channel, mut compositor) = channel();
    for buffer in [5, 6] {
        let (header, pixels) = picture(buffer, buffer as u8);
        write_picture(&mut compositor, &header, &pixels).unwrap();
    }
    let never = AtomicBool::new(false);
    for buffer in [6, 5] {
        let Waited::Picture(header, pixels) = channel.take(buffer, &never).unwrap() else {
            panic!("stopped");
        };
        assert_eq!(header.buffer, buffer);
        assert!(pixels.iter().all(|byte| *byte == buffer as u8));
    }
}

#[test]
fn only_the_newest_picture_of_a_buffer_is_kept() {
    let (channel, mut compositor) = channel();
    for fill in [1, 2] {
        let (header, pixels) = picture(4, fill);
        write_picture(&mut compositor, &header, &pixels).unwrap();
    }
    // Both are read by the thread before the wait looks: the last one is what is left.
    std::thread::sleep(Duration::from_millis(200));
    let never = AtomicBool::new(false);
    let Waited::Picture(_, pixels) = channel.take(4, &never).unwrap() else {
        panic!("stopped");
    };
    assert_eq!(pixels[0], 2);
}

#[test]
fn a_wait_that_was_stopped_ends_without_a_picture() {
    let (channel, _compositor) = channel();
    let stopped = AtomicBool::new(true);
    assert!(matches!(channel.take(1, &stopped), Ok(Waited::Stopped)));
}

#[test]
fn a_channel_that_closed_ends_the_wait_with_the_reason() {
    let (channel, compositor) = channel();
    drop(compositor);
    let never = AtomicBool::new(false);
    let error = channel.take(1, &never).err().unwrap();
    assert!(error.to_string().contains("closed"), "{error}");
}

#[test]
fn a_message_out_of_step_is_an_error_and_not_a_picture() {
    let (channel, mut compositor) = channel();
    compositor.write_all(&[0xAB; 64]).unwrap();
    let never = AtomicBool::new(false);
    let error = channel.take(1, &never).err().unwrap();
    assert!(error.to_string().contains("out of step"), "{error}");
}

#[test]
fn only_a_socket_and_only_when_the_switch_says_so_is_the_channel() {
    let socket = || OwnedFd::from(UnixStream::pair().unwrap().0);
    assert!(PixelChannel::adopt(Some("1"), socket()).is_some());
    assert!(PixelChannel::adopt(None, socket()).is_none());
    assert!(PixelChannel::adopt(Some("0"), socket()).is_none());
    assert!(PixelChannel::adopt(Some(""), socket()).is_none());
    // A file is no channel, even if the switch is set: a journal that is a socket is the risk.
    let file = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
    assert!(PixelChannel::adopt(Some("1"), file).is_none());
}

#[test]
fn no_more_pictures_are_kept_than_the_most_and_a_newer_one_of_a_kept_buffer_is_not_one_more() {
    let (channel, _compositor) = channel();
    let shared = &channel.0;
    for buffer in 0..MOST_KEPT as u32 {
        let (header, pixels) = picture(buffer, 1);
        shared.keep(header, pixels);
    }
    // At the most already: a newer picture of a buffer that is kept replaces it.
    let (header, pixels) = picture(0, 7);
    shared.keep(header, pixels);
    assert!(locked(&shared.inbox).closed.is_none());
    assert_eq!(locked(&shared.inbox).kept[&0].1[0], 7);
    // A buffer that is not kept is one more than can be: the channel is gone wrong.
    let (header, pixels) = picture(1000, 1);
    shared.keep(header, pixels);
    assert!(locked(&shared.inbox).closed.is_some());
}
