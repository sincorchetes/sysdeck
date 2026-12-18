mod common;

use common::*;
use sysdeck_ipp::{Error, JobState, JobsQuery, WhichJobs, wire::Value};

#[test]
fn get_jobs_of_the_user_over_all_queues() {
    let fake = serve(vec![ok(vec![job_group(7, "one"), job_group(8, "two")])]);
    let jobs = fake.client().get_jobs(&JobsQuery::default()).unwrap();
    assert_eq!(jobs.iter().map(|j| j.id.get()).collect::<Vec<_>>(), [7, 8]);
    assert_eq!(jobs[0].state, JobState::Processing);
    assert_eq!(jobs[0].printer.as_ref().unwrap().as_str(), "hp");
    let seen = fake.finish();
    assert!(seen[0].head.starts_with("POST / HTTP/1.1\r\n"));
    assert_eq!(seen[0].message.code, 0x000A);
    assert_eq!(
        texts(operation_value(&seen[0], "printer-uri")),
        "ipp://localhost/"
    );
    assert_eq!(
        operation_value(&seen[0], "my-jobs"),
        Some(Value::Boolean(true))
    );
    assert_eq!(
        texts(operation_value(&seen[0], "which-jobs")),
        "not-completed"
    );
    assert_eq!(
        texts(operation_value(&seen[0], "requesting-user-name")),
        "alice"
    );
    assert_eq!(
        operation_value(&seen[0], "limit"),
        Some(Value::Integer(2000))
    );
    assert!(operation_value(&seen[0], "first-job-id").is_none());
}

#[test]
fn get_jobs_of_one_queue_in_pages() {
    let fake = serve(vec![ok(vec![]), ok(vec![]), ok(vec![])]);
    let client = fake.client();
    let query = |which, mine_only| JobsQuery {
        printer: Some(name("hp")),
        which,
        mine_only,
        limit: 25,
        first_job_id: Some(id(100)),
    };
    client
        .get_jobs(&query(WhichJobs::Completed, false))
        .unwrap();
    client.get_jobs(&query(WhichJobs::All, true)).unwrap();
    client
        .get_jobs(&query(WhichJobs::NotCompleted, true))
        .unwrap();
    let seen = fake.finish();
    assert!(seen[0].head.starts_with("POST /printers/hp HTTP/1.1\r\n"));
    assert_eq!(
        texts(operation_value(&seen[0], "printer-uri")),
        "ipp://localhost/printers/hp"
    );
    assert_eq!(texts(operation_value(&seen[0], "which-jobs")), "completed");
    assert_eq!(texts(operation_value(&seen[1], "which-jobs")), "all");
    assert_eq!(
        texts(operation_value(&seen[2], "which-jobs")),
        "not-completed"
    );
    assert_eq!(
        operation_value(&seen[0], "my-jobs"),
        Some(Value::Boolean(false))
    );
    assert_eq!(
        operation_value(&seen[1], "my-jobs"),
        Some(Value::Boolean(true))
    );
    assert_eq!(operation_value(&seen[0], "limit"), Some(Value::Integer(25)));
    assert_eq!(
        operation_value(&seen[0], "first-job-id"),
        Some(Value::Integer(100))
    );
}

#[test]
fn the_limit_of_get_jobs_is_clamped_and_enforced_on_the_answer() {
    let fake = serve(vec![
        ok(vec![]),
        ok(vec![]),
        ok((1..=5).map(|i| job_group(i, "j")).collect()),
    ]);
    let client = fake.client();
    let with_limit = |limit| JobsQuery {
        limit,
        ..JobsQuery::default()
    };
    client.get_jobs(&with_limit(0)).unwrap();
    client.get_jobs(&with_limit(usize::MAX)).unwrap();
    assert_eq!(client.get_jobs(&with_limit(3)).unwrap().len(), 3);
    let seen = fake.finish();
    assert_eq!(operation_value(&seen[0], "limit"), Some(Value::Integer(1)));
    assert_eq!(
        operation_value(&seen[1], "limit"),
        Some(Value::Integer(2000))
    );
}

#[test]
fn get_job_asks_by_uri() {
    let fake = serve(vec![ok(vec![job_group(42, "report")])]);
    let job = fake.client().get_job(id(42)).unwrap();
    assert_eq!(job.name.as_str(), "report");
    let seen = fake.finish();
    assert!(seen[0].head.starts_with("POST /jobs/ HTTP/1.1\r\n"));
    assert_eq!(seen[0].message.code, 0x0009);
    assert_eq!(
        texts(operation_value(&seen[0], "job-uri")),
        "ipp://localhost/jobs/42"
    );
    assert_eq!(
        texts(operation_value(&seen[0], "requesting-user-name")),
        "alice"
    );
}

#[test]
fn get_job_with_no_job_in_the_answer_is_malformed() {
    let fake = serve(vec![ok(vec![])]);
    assert_eq!(fake.client().get_job(id(1)), Err(Error::Malformed("job")));
}

#[test]
fn cancel_hold_and_release_send_their_operations() {
    let fake = serve(vec![ok(vec![]), ok(vec![]), ok(vec![])]);
    let client = fake.client();
    client.cancel_job(id(3)).unwrap();
    client.hold_job(id(4)).unwrap();
    client.release_job(id(5)).unwrap();
    let seen = fake.finish();
    let sent: Vec<_> = seen
        .iter()
        .map(|s| (s.message.code, texts(operation_value(s, "job-uri"))))
        .collect();
    assert_eq!(
        sent,
        [
            (0x0008, "ipp://localhost/jobs/3".to_owned()),
            (0x000C, "ipp://localhost/jobs/4".to_owned()),
            (0x000D, "ipp://localhost/jobs/5".to_owned())
        ]
    );
    assert!(
        seen.iter()
            .all(|s| s.head.starts_with("POST /jobs/ HTTP/1.1\r\n"))
    );
}
