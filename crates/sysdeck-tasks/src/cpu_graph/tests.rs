use super::*;

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn the_average_skips_cores_without_a_reading() {
    assert_eq!(average(&[Some(10.0), None, Some(30.0)]), Some(20.0));
}

#[test]
fn the_average_of_nothing_is_nothing() {
    assert_eq!(average(&[]), None);
    assert_eq!(average(&[None, None]), None);
}

#[test]
fn the_title_carries_the_latest_figure_and_the_graph_follows() {
    let mut history = History::default();
    history.push(80.0);
    history.push(12.34);
    let lines = lines(&history, 4);
    assert_eq!(lines.len(), 1 + GRAPH_ROWS);
    assert_eq!(text(&lines[0]), "CPU history 12.3%");
    assert!(lines[1..].iter().all(|l| text(l).chars().count() == 4));
}

#[test]
fn the_title_is_translated() {
    assert_eq!(
        t!("graph.cpu", locale = "es-ES", percent = "5.0"),
        "Historial de CPU 5.0%"
    );
}
