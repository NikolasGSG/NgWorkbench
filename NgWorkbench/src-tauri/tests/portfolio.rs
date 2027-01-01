//! Portfolio health service tests against the encrypted SQLite cache.

use std::path::PathBuf;

use ngworkbench_lib::core::domain::{now_ms, Decision, Project, Task, TaskDependency, TaskStatus};
use ngworkbench_lib::core::health::{HealthFlag, HealthStatus, HealthThresholds};
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::portfolio::portfolio_health;
use ngworkbench_lib::core::repositories::{
    create_decision, create_project, create_task, create_task_dependency, set_task_due_date,
    set_task_status, soft_delete_project,
};
use ngworkbench_lib::error::ErrorKind;

const KEY: [u8; 32] = [13u8; 32];
const DAY: i64 = 86_400_000;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-portfolio-{}-{}.db", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
    p
}

#[test]
fn portfolio_health_reports_each_live_project() {
    let p = tmp("live");
    let conn = open_cache(&p, &KEY).unwrap();
    let start = now_ms();

    // Active project: an overdue open task blocked by another open task, one
    // decision, and activity that is ten days old at evaluation time.
    let active = Project::new("Active", "/tmp/active").unwrap();
    create_project(&conn, &active).unwrap();
    let task_a = Task::new(&active.id, "A").unwrap();
    let task_b = Task::new(&active.id, "B").unwrap();
    create_task(&conn, &task_a).unwrap();
    create_task(&conn, &task_b).unwrap();
    create_task_dependency(
        &conn,
        &TaskDependency::new(&task_a.id, &task_b.id).unwrap(),
    )
    .unwrap();
    // Due in two days, but evaluated ten days from now, so it is overdue.
    set_task_due_date(&conn, &task_a.id, Some(start + 2 * DAY)).unwrap();
    let decided = Decision::new(&active.id, "Pick stack", "SQLite").unwrap();
    create_decision(&conn, &decided).unwrap();

    let done = Project::new("Done", "/tmp/done").unwrap();
    create_project(&conn, &done).unwrap();
    let task = Task::new(&done.id, "Ship").unwrap();
    create_task(&conn, &task).unwrap();
    set_task_status(&conn, &task.id, TaskStatus::Done).unwrap();

    let removed = Project::new("Removed", "/tmp/removed").unwrap();
    create_project(&conn, &removed).unwrap();
    soft_delete_project(&conn, &removed.id).unwrap();

    let thresholds = HealthThresholds::new(5, 30).unwrap();
    // One extra minute keeps the activity age at exactly ten whole days.
    let check_now = start + 10 * DAY + 60_000;
    let report = portfolio_health(&conn, &thresholds, check_now).unwrap();
    assert_eq!(report.len(), 2);
    assert!(report.iter().all(|h| h.project_id != removed.id));

    let a = report.iter().find(|h| h.project_id == active.id).unwrap();
    assert_eq!(a.status, HealthStatus::Blocked);
    assert_eq!(
        a.flags,
        vec![HealthFlag::Late, HealthFlag::Blocked, HealthFlag::Stalled]
    );
    assert_eq!(a.open_tasks, 2);
    assert_eq!(a.done_tasks, 0);
    assert_eq!(a.cancelled_tasks, 0);
    assert_eq!(a.overdue_tasks, 1);
    assert_eq!(a.blocked_tasks, 1);
    assert_eq!(a.last_activity_ms, Some(decided.created_at));
    assert_eq!(a.days_since_activity, Some(10));
    assert_eq!(a.stalled_days, 5);
    assert_eq!(a.inactive_days, 30);

    let d = report.iter().find(|h| h.project_id == done.id).unwrap();
    assert_eq!(d.status, HealthStatus::Complete);
    assert!(d.flags.is_empty());
    assert_eq!(d.open_tasks, 0);
    assert_eq!(d.done_tasks, 1);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn portfolio_health_validates_thresholds_and_handles_an_empty_portfolio() {
    let p = tmp("empty");
    let conn = open_cache(&p, &KEY).unwrap();
    let start = now_ms();
    assert!(portfolio_health(&conn, &HealthThresholds::default(), start)
        .unwrap()
        .is_empty());
    // The bounds 1 and 365 are valid even with no projects.
    assert!(
        portfolio_health(&conn, &HealthThresholds::new(1, 365).unwrap(), start)
            .unwrap()
            .is_empty()
    );

    for (stalled, inactive) in [(0, 14), (7, 0), (366, 14), (7, 366), (-1, 14)] {
        let bad = HealthThresholds {
            stalled_days: stalled,
            inactive_days: inactive,
        };
        let err = portfolio_health(&conn, &bad, start).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation);
        assert!(HealthThresholds::new(stalled, inactive).is_err());
    }
    drop(conn);
    let _ = std::fs::remove_file(&p);
}
