use ratatui::{Terminal, backend::TestBackend};
use sysdeck_packagekit::Plan;

use super::{Question, draw_confirm};

fn screen(plan: &Plan, warning: Option<&str>) -> String {
    let question = Question {
        title: "Install".into(),
        question: "Install bash?".into(),
        details: vec![],
        warning: warning.map(str::to_owned),
        hint: "y: yes".into(),
    };
    let mut terminal = Terminal::new(TestBackend::new(90, 14)).unwrap();
    terminal
        .draw(|f| draw_confirm(f, f.area(), &question, Some(plan)))
        .unwrap();
    terminal.backend().to_string()
}

#[test]
fn the_question_says_what_would_change_and_names_what_would_go() {
    let plan = Plan {
        updating: 1,
        installing: 2,
        downgrading: 3,
        removing: (0..10).map(|n| format!("lib{n}")).collect(),
    };
    let text = screen(&plan, Some("restart needed"));
    for wanted in [
        "Install bash?",
        "1 to update",
        "2 new",
        "3 to downgrade",
        "Removes: lib0",
        "and 2 more",
        "restart needed",
        "y: yes",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn a_plan_of_nothing_says_so() {
    let text = screen(&Plan::default(), None);
    assert!(text.contains("nothing would change"), "{text}");
    assert!(
        !text.contains("downgrade") && !text.contains("Removes"),
        "{text}"
    );
}
