use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::{netconf::IpConfig, netplan::Section};

use super::*;

fn interface(name: &str, section: Section, over: &[&str]) -> Interface {
    Interface {
        name: name.into(),
        section,
        file: "50-x.yaml".into(),
        enabled: true,
        over: over.iter().map(|n| (*n).to_owned()).collect(),
        ip: IpConfig::default(),
    }
}

fn loaded() -> NetplanView {
    let mut view = NetplanView::default();
    view.apply(Answer::Read(Ok(vec![
        interface("ens3", Section::Ethernet, &[]),
        interface("ens4", Section::Ethernet, &[]),
        interface("ens3.5", Section::Vlan, &["ens3"]),
    ])));
    view
}

fn press(view: &mut NetplanView, keys: &str) -> Step {
    keys.chars().fold(Step::Stay, |_, c| {
        view.handle_key(match c {
            '\n' => KeyCode::Enter,
            '\t' => KeyCode::Tab,
            c => KeyCode::Char(c),
        })
    })
}

fn asked(step: Step) -> Change {
    match step {
        Step::Ask(Request::Change(change)) => change,
        other => panic!("no change: {other:?}"),
    }
}

fn screen(view: &NetplanView) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| view.draw(f, f.area())).unwrap();
    let cells = terminal.backend().buffer().content();
    cells.iter().map(|c| c.symbol()).collect()
}

#[test]
fn turning_an_interface_off_asks_first() {
    let mut view = loaded();
    assert_eq!(press(&mut view, "a"), Step::Stay);
    assert_eq!(
        asked(press(&mut view, "y")),
        Change::SetEnabled("ens3".into(), false)
    );
}

#[test]
fn only_what_netplan_makes_is_deleted() {
    let mut view = loaded();
    press(&mut view, "x");
    assert!(view.modal.is_none() && view.note.is_some());
    assert_eq!(
        asked(press(&mut view, "jjxy")),
        Change::Delete("ens3.5".into())
    );
}

#[test]
fn a_vlan_and_a_bridge_are_made_from_their_forms() {
    let mut view = loaded();
    let step = press(&mut view, "vvlan7\t\t7\ny");
    assert_eq!(
        asked(step),
        Change::AddVlan {
            name: "vlan7".into(),
            link: "ens3".into(),
            id: 7
        }
    );
    // ens3 already carries a VLAN, so only ens4 can join a bridge.
    let mut view = loaded();
    let step = press(&mut view, "bbr0\t \ny");
    assert_eq!(
        asked(step),
        Change::AddBridge {
            name: "br0".into(),
            members: vec!["ens4".into()]
        }
    );
}

#[test]
fn a_form_that_cannot_be_is_not_taken() {
    let mut view = loaded();
    assert_eq!(press(&mut view, "bbr0\ny"), Step::Stay);
    assert!(matches!(view.modal, Some(Modal::Make(..))));
}

#[test]
fn a_change_on_trial_is_kept_undone_or_expires() {
    let mut view = loaded();
    view.apply(Answer::Applied(Ok((1, 42))));
    assert!(screen(&view).contains("42"));
    assert_eq!(press(&mut view, "a"), Step::Stay);
    assert!(view.modal.is_none(), "nothing else while on trial");
    assert_eq!(press(&mut view, "y"), Step::Ask(Request::Keep));
    view.apply(Answer::Kept(Ok(())));
    assert!(view.trial.is_none());
    view.apply(Answer::Applied(Ok((2, 2))));
    assert_eq!(press(&mut view, "n"), Step::Ask(Request::Undo));
    view.apply(Answer::Undone(Ok(())));
    view.apply(Answer::Applied(Ok((3, 2))));
    view.apply(Answer::Tick(2, 0));
    assert_eq!(view.trial, Some((3, 2)), "an earlier trial does not count");
    view.apply(Answer::Tick(3, 1));
    assert_eq!(view.trial, Some((3, 1)));
    view.apply(Answer::Tick(3, 0));
    assert!(view.trial.is_none() && view.note.is_some());
}

#[test]
fn a_refused_change_is_told_and_escape_leaves() {
    let mut view = loaded();
    view.apply(Answer::Applied(Err("it is in use".into())));
    assert!(screen(&view).contains("it is in use"));
    assert_eq!(view.handle_key(KeyCode::Esc), Step::Close);
}

#[test]
fn a_service_that_was_not_given_its_files_is_said_with_the_command_in_both_languages() {
    use sysdeck_core::grant;
    let refused = zbus::Error::from(grant::NETWORK.refused());
    assert_eq!(
        job::said(refused),
        "sysdeck-netd has not been given the files of netplan. As root, run: sysdeck-grant \
         enable netd"
    );
    let spanish = rust_i18n::t!("not_granted", locale = "es-ES", command = "sysdeck-grant x");
    assert_eq!(
        spanish,
        "A sysdeck-netd no se le han dado los archivos de netplan. Como root, ejecuta: \
         sysdeck-grant x"
    );
    let of_another = zbus::Error::from(grant::GROUPS.refused());
    assert!(!job::said(of_another).contains("sysdeck-netd has not been given"));
    let failed = zbus::Error::FDO(Box::new(zbus::fdo::Error::Failed("a\u{1b}b".into())));
    let said = job::said(failed);
    assert!(said.contains("ab") && !said.contains('\u{1b}'), "{said}");
}
