use ssh_key::{Algorithm, rand_core::OsRng};
use tokio::{
    io::{DuplexStream, duplex},
    net::UnixListener,
};

use super::*;
use crate::store::tests::Folder;

fn key(comment: &str) -> PrivateKey {
    let mut key = PrivateKey::random(&mut OsRng, Algorithm::Ed25519).unwrap();
    key.set_comment(comment);
    key
}

fn framed(body: &[u8]) -> Vec<u8> {
    let mut out = u32::try_from(body.len()).unwrap().to_be_bytes().to_vec();
    out.extend_from_slice(body);
    out
}

/// An agent that reads one request and says `answer` (already framed), handing the request
/// back to the test.
fn agent_that_says(answer: Vec<u8>) -> (DuplexStream, tokio::task::JoinHandle<Vec<u8>>) {
    let (ours, mut theirs) = duplex(64 * 1024);
    let task = tokio::spawn(async move {
        let mut head = [0_u8; 4];
        theirs.read_exact(&mut head).await.unwrap();
        let mut request = vec![0_u8; u32::from_be_bytes(head) as usize];
        theirs.read_exact(&mut request).await.unwrap();
        theirs.write_all(&answer).await.unwrap();
        request
    });
    (ours, task)
}

fn identities_answer(blobs: &[(Vec<u8>, &str)]) -> Vec<u8> {
    let mut body = vec![IDENTITIES_ANSWER];
    body.extend_from_slice(&u32::try_from(blobs.len()).unwrap().to_be_bytes());
    for (blob, comment) in blobs {
        put_string(&mut body, blob);
        put_string(&mut body, comment.as_bytes());
    }
    framed(&body)
}

#[tokio::test]
async fn the_keys_the_agent_holds_are_told_by_their_fingerprints() {
    let (one, two) = (key("one"), key("two"));
    let answer = identities_answer(&[
        (one.public_key().to_bytes().unwrap(), "one"),
        (b"not a key".to_vec(), "junk"),
        (two.public_key().to_bytes().unwrap(), "two"),
    ]);
    let (mut agent, request) = agent_that_says(answer);
    let held = identities_over(&mut agent).await.unwrap();
    assert_eq!(request.await.unwrap(), [REQUEST_IDENTITIES]);
    assert_eq!(
        held,
        [
            one.fingerprint(HashAlg::Sha256).to_string(),
            two.fingerprint(HashAlg::Sha256).to_string()
        ]
    );
}

#[tokio::test]
async fn an_agent_with_no_keys_holds_none() {
    let (mut agent, _) = agent_that_says(identities_answer(&[]));
    assert_eq!(identities_over(&mut agent).await, Ok(vec![]));
}

#[tokio::test]
async fn what_makes_no_sense_is_broken_and_a_no_is_a_refusal() {
    let truncated = {
        let mut body = vec![IDENTITIES_ANSWER];
        body.extend_from_slice(&5_u32.to_be_bytes());
        framed(&body)
    };
    let too_big = u32::try_from(MAX_ANSWER + 1).unwrap();
    for (answer, expected) in [
        (framed(&[FAILURE]), Error::Refused),
        (framed(&[99]), Error::Broken),
        (truncated, Error::Broken),
        (0_u32.to_be_bytes().to_vec(), Error::Broken),
        (u32::MAX.to_be_bytes().to_vec(), Error::Broken),
        (too_big.to_be_bytes().to_vec(), Error::Broken),
    ] {
        let (mut agent, _) = agent_that_says(answer);
        assert_eq!(identities_over(&mut agent).await, Err(expected));
    }
}

#[tokio::test]
async fn an_agent_that_closes_on_us_is_broken() {
    let (mut ours, theirs) = duplex(1024);
    drop(theirs);
    assert_eq!(identities_over(&mut ours).await, Err(Error::Broken));
}

#[tokio::test]
async fn a_key_is_taken_out_by_its_public_blob() {
    let one = key("one");
    let (mut agent, request) = agent_that_says(framed(&[SUCCESS]));
    assert_eq!(remove_over(&mut agent, one.public_key()).await, Ok(()));
    let sent = request.await.unwrap();
    let mut body = &sent[1..];
    assert_eq!(sent[0], REMOVE_IDENTITY);
    assert_eq!(
        take_string(&mut body).unwrap(),
        one.public_key().to_bytes().unwrap()
    );
    let (mut agent, _) = agent_that_says(framed(&[FAILURE]));
    assert_eq!(
        remove_over(&mut agent, one.public_key()).await,
        Err(Error::Refused)
    );
}

#[tokio::test]
async fn a_key_is_given_with_its_secret_part_and_its_comment() {
    let one = key("laptop");
    let (mut agent, request) = agent_that_says(framed(&[SUCCESS]));
    assert_eq!(add_over(&mut agent, &one).await, Ok(()));
    let sent = request.await.unwrap();
    assert_eq!(sent[0], ADD_IDENTITY);
    let mut body = &sent[1..];
    assert_eq!(take_string(&mut body).unwrap(), b"ssh-ed25519");
    assert_eq!(take_string(&mut body).unwrap().len(), 32, "the public half");
    assert_eq!(take_string(&mut body).unwrap().len(), 64, "the secret half");
    assert_eq!(take_string(&mut body).unwrap(), b"laptop");
    assert!(body.is_empty());
}

#[tokio::test]
async fn a_locked_key_is_never_sent() {
    let locked = key("x").encrypt(&mut OsRng, "pass").unwrap();
    let (mut agent, _) = agent_that_says(framed(&[SUCCESS]));
    assert_eq!(add_over(&mut agent, &locked).await, Err(Error::Broken));
}

#[tokio::test]
async fn an_agent_that_says_no_to_a_key_is_a_refusal() {
    let (mut agent, _) = agent_that_says(framed(&[FAILURE]));
    assert_eq!(add_over(&mut agent, &key("x")).await, Err(Error::Refused));
}

#[tokio::test]
async fn no_socket_or_nobody_on_it_is_no_agent() {
    assert_eq!(identities(None).await, Err(Error::NoAgent));
    let folder = Folder::new();
    let path = folder.0.join("none.sock");
    assert_eq!(identities(Some(&path)).await, Err(Error::NoAgent));
    assert_eq!(
        remove(None, key("x").public_key()).await,
        Err(Error::NoAgent)
    );
    assert_eq!(add(None, &key("x")).await, Err(Error::NoAgent));
}

#[tokio::test]
async fn a_real_socket_is_talked_to() {
    let folder = Folder::new();
    let path = folder.0.join("agent.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let one = key("one");
    let answer = identities_answer(&[(one.public_key().to_bytes().unwrap(), "one")]);
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0_u8; 5];
        stream.read_exact(&mut request).await.unwrap();
        stream.write_all(&answer).await.unwrap();
    });
    let held = identities(Some(&path)).await.unwrap();
    assert_eq!(held, [one.fingerprint(HashAlg::Sha256).to_string()]);
}

#[tokio::test]
async fn an_agent_of_another_user_is_not_spoken_to() {
    let folder = Folder::new();
    let path = folder.0.join("theirs.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let accepting = tokio::spawn(async move { listener.accept().await.map(|_| ()) });
    let someone_else = rustix::process::getuid().as_raw() + 1;
    let connected = connect_as(Some(&path), someone_else).await;
    assert_eq!(connected.err(), Some(Error::Stranger));
    accepting.await.unwrap().unwrap();
}

#[tokio::test]
async fn an_answer_of_the_largest_size_is_read_and_one_byte_more_is_not() {
    let mut body = vec![FAILURE];
    body.resize(MAX_ANSWER, 0);
    let (mut agent, _) = agent_that_says(framed(&body));
    assert_eq!(identities_over(&mut agent).await, Err(Error::Refused));
    assert_eq!(MAX_ANSWER, 256 * 1024);
}

#[tokio::test]
async fn at_most_so_many_keys_are_read_from_an_answer() {
    let blob = key("k").public_key().to_bytes().unwrap();
    let many = vec![(blob, "k"); MAX_IDENTITIES + 10];
    let (mut agent, _) = agent_that_says(identities_answer(&many));
    assert_eq!(
        identities_over(&mut agent).await.unwrap().len(),
        MAX_IDENTITIES
    );
}

#[test]
fn a_string_is_read_off_the_front_and_the_rest_is_left() {
    let mut bytes: &[u8] = &[0, 0, 0, 2, b'h', b'i', 9];
    assert_eq!(take_string(&mut bytes), Some(&b"hi"[..]));
    assert_eq!(bytes, [9]);
    let mut short: &[u8] = &[0, 0, 0, 5, 1];
    assert_eq!(take_string(&mut short), None);
    let mut none: &[u8] = &[0, 0];
    assert_eq!(take_string(&mut none), None);
}

#[tokio::test]
async fn an_answer_that_says_it_is_too_big_is_refused_before_it_is_read() {
    let mut body = vec![FAILURE];
    body.resize(MAX_ANSWER + 1, 0);
    let (mut agent, _) = agent_that_says(framed(&body));
    assert_eq!(identities_over(&mut agent).await, Err(Error::Broken));
}
