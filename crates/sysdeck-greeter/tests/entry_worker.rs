//! The login screen against the conversation of the real worker, over a socket: only PAM is a
//! fake. What one side writes is what the other side has to understand.

use std::{
    fs,
    os::unix::{
        fs::{MetadataExt, PermissionsExt},
        net::UnixStream,
    },
    thread,
    time::Duration,
};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sysdeck_entry::catalog::{Catalog, Trust};
use sysdeck_entry_worker::{Pam, Refusal, serve};
use sysdeck_greeter::{
    backend::Backend,
    entry::Entry,
    login::{Note, Step},
    screen::Screen,
};
use sysdeck_pam::{Conversation, Failure, Reply, Step as PamStep, Style, UserName};

/// Says hello, asks for a password and takes `right`.
struct Password;

impl Pam for Password {
    type Login = String;

    fn authorize(
        &mut self,
        user: &UserName,
        mut conversation: Box<dyn Conversation>,
    ) -> Result<String, Refusal> {
        conversation.ask(Style::Info, b"Welcome");
        match conversation.ask(Style::Hidden, b"Password: ") {
            Reply::Answer(secret) if secret.as_bytes() == b"right" => Ok(user.as_str().to_owned()),
            // 7 is AUTH_ERR.
            _ => Err(Refusal::Authentication(
                Failure::check(PamStep::Authenticate, 7).unwrap_err(),
            )),
        }
    }
}

fn catalog() -> Catalog {
    let dir = std::env::temp_dir().join(format!("sysdeck-greeter-worker-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    let file = dir.join("sway.desktop");
    fs::write(&file, "[Desktop Entry]\nName=Sway\nExec=/bin/sh\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    let trust = Trust::new(fs::metadata(&dir).unwrap().uid(), &dir);
    let catalog = Catalog::load(std::slice::from_ref(&dir), "en", &trust);
    fs::remove_dir_all(&dir).unwrap();
    catalog
}

fn enter<B: Backend>(screen: &mut Screen<B>, text: &str) {
    let press = |code| KeyEvent::new(code, KeyModifiers::NONE);
    for c in text.chars() {
        screen.key(press(KeyCode::Char(c)));
    }
    screen.key(press(KeyCode::Enter));
}

#[test]
fn a_wrong_password_and_then_a_login_as_far_as_the_session_chosen() {
    let (greeter, manager) = UnixStream::pair().unwrap();
    greeter
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let worker = thread::spawn(move || {
        let ready = serve(manager, &mut Password, &catalog(), false)
            .unwrap()
            .unwrap();
        (ready.login, ready.session.id)
    });
    let mut link = Some(greeter);
    let entry = Entry::new(move || link.take().ok_or(std::io::ErrorKind::NotFound.into())).unwrap();
    let sessions = entry.sessions();
    let mut screen = Screen::new(entry, sessions);

    enter(&mut screen, "ana");
    assert!(matches!(
        screen.login().step(),
        Step::Asking { secret: true, .. }
    ));
    enter(&mut screen, "wrong");
    assert_eq!(*screen.login().step(), Step::User);
    assert_eq!(screen.login().notes(), [Note::Rejected]);

    enter(&mut screen, "ana");
    enter(&mut screen, "right");
    assert_eq!(*screen.login().step(), Step::Ready);
    // The worker now has the session chosen. `Started` is for `run_session`, which needs a
    // session to open: here the worker ends, and the screen is not waited for.
    let started = thread::spawn(move || worker.join().unwrap());
    screen.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert_eq!(started.join().unwrap(), ("ana".into(), "sway".into()));
}
