//! Tests for progress reports.

use std::sync::Mutex;

use super::*;

#[test]
fn each_stage_says_what_is_running_or_what_the_run_waits_for() {
    assert_eq!(
        Stage::Queued { ahead: 1 }.to_string(),
        "waiting for 1 other run in this worktree to finish"
    );
    assert_eq!(
        Stage::Queued { ahead: 3 }.to_string(),
        "waiting for 3 other runs in this worktree to finish"
    );
    assert_eq!(Stage::Test.to_string(), "running the test command");
    assert_eq!(
        Stage::Verify {
            name: "lint",
            number: 2,
            total: 3
        }
        .to_string(),
        "running `lint`, verify command 2 of 3, with 1 left after it"
    );
}

#[test]
fn a_progress_reports_to_its_function_and_none_reports_nowhere() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let progress = Progress::new(move |stage| sink.lock().unwrap().push(stage.to_string()));
    progress.clone().report(&Stage::Test);
    Progress::none().report(&Stage::Test);
    Progress::default().report(&Stage::Queued { ahead: 2 });
    assert_eq!(*seen.lock().unwrap(), ["running the test command"]);
    assert_eq!(format!("{progress:?}"), "Progress(\"reporting\")");
    assert_eq!(format!("{:?}", Progress::none()), "Progress(\"none\")");
}
