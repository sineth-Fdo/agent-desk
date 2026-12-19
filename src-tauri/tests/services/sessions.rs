use std::path::Path;
use std::process::Stdio;
use std::time::Instant;

use agentdesk_lib::domain::process::ServiceState::{Running, Stopped, Stopping, Unknown};
use agentdesk_lib::infrastructure::database::process_runs::{self, OpenRun};
use agentdesk_lib::process::supervisor::StartError;

use super::*;

/// Starts a process the way a session does that is killed right afterwards.
async fn leave_behind(
    session: &Session,
    service_id: &str,
    run_id: &str,
    containment: &Containment,
) -> tokio::process::Child {
    record(session, service_id, run_id, &boot_id()).await;
    let arguments = ["300".to_owned()];
    let environment: Vec<_> = std::env::vars_os().collect();
    let variables = environment.iter().map(|(k, v)| (&**k, &**v));
    let child = containment
        .command(run_id, Path::new("/usr/bin/sleep"), &arguments, variables)
        .current_dir(&session.project)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let group = containment.group(run_id);
    eventually("the process is in its group", async || {
        (!group.is_empty()).then_some(())
    })
    .await;
    child
}

async fn record(session: &Session, service_id: &str, run_id: &str, boot_id: &str) {
    let run = OpenRun {
        id: run_id.to_owned(),
        service_id: service_id.to_owned(),
        boot_id: boot_id.to_owned(),
    };
    let insert = move |connection: &mut _| process_runs::insert(connection, &run);
    session.database.call(insert).await.unwrap();
}

async fn open_runs(session: &Session) -> usize {
    let list = |connection: &mut _| process_runs::list_open(connection);
    session.database.call(list).await.unwrap().len()
}

fn boot_id() -> String {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    id.trim().to_owned()
}

#[test]
fn a_process_of_a_crashed_session_is_found_and_can_be_stopped() {
    block_on(async {
        for containment in [Containment::detect().await, Containment::Marker] {
            let session = Session::new().await;
            let id = session.add(command("API", "sleep 300")).await;
            let run = format!("test-{}", free_port());
            let mut child = leave_behind(&session, &id, &run, &containment).await;

            let next = session.next().await;
            assert_eq!(next.state(&id).await, Unknown);
            let start = services::start(&next.database, &next.supervisor, id.clone()).await;
            assert!(matches!(
                start,
                Err(services::ServiceError::Start(StartError::LeftOver(name))) if name == "API"
            ));
            // In the test, this process has to collect it. After a real crash, systemd does.
            tokio::join!(next.stop(&id), async { child.wait().await.unwrap() });
            assert_eq!(next.states(&id), [Unknown, Stopping, Stopped]);
            assert_eq!(open_runs(&next).await, 0);
            assert!(processes_of(&session).is_empty());
        }
    });
}

#[test]
fn runs_that_are_over_are_not_shown_as_running() {
    block_on(async {
        let session = Session::new().await;
        let id = session.add(command("API", "sleep 300")).await;
        // The computer was restarted, or the process ended while AgentDesk was not there.
        record(&session, &id, "test-other-boot", "another-boot").await;
        record(&session, &id, "test-gone", &boot_id()).await;
        let next = session.next().await;
        assert_eq!(next.state(&id).await, Stopped);
        assert_eq!(open_runs(&next).await, 0);
    });
}

#[test]
fn closing_stops_everything_and_refuses_new_starts() {
    block_on(async {
        let session = Session::new().await;
        let mut ids = Vec::new();
        for name in ["API", "Web"] {
            let (details, _) = server(name, "");
            ids.push(session.add(details).await);
            session.start(ids.last().unwrap()).await;
        }
        for id in &ids {
            session.wait_for(id, Running).await;
        }
        session.supervisor.shut_down().await;
        assert!(!session.supervisor.has_active());
        assert!(processes_of(&session).is_empty());
        assert_eq!(open_runs(&session).await, 0);
        let start = services::start(&session.database, &session.supervisor, ids.remove(0)).await;
        assert!(matches!(
            start,
            Err(services::ServiceError::Start(StartError::Closing))
        ));
    });
}

#[test]
fn a_start_during_closing_leaves_nothing_behind() {
    block_on(async {
        for delay in [0, 1, 2, 4, 8, 16] {
            let session = Session::new().await;
            let id = session.add(command("API", "sleep 300")).await;
            let close = async {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                session.supervisor.shut_down().await;
            };
            let start = services::start(&session.database, &session.supervisor, id);
            let _ = tokio::join!(start, close);
            assert!(!session.supervisor.has_active());
            assert!(processes_of(&session).is_empty());
            assert_eq!(open_runs(&session).await, 0);
        }
    });
}

#[test]
fn closing_can_be_forced() {
    block_on(async {
        let session = Session::new().await;
        let (mut details, _) = server("API", "--ignore-term");
        details.stop_timeout_ms = 60_000;
        let id = session.add(details).await;
        session.start(&id).await;
        session.wait_for(&id, Running).await;
        let started = Instant::now();
        let force = async {
            session.wait_for(&id, Stopping).await;
            session.supervisor.force_shut_down();
        };
        tokio::join!(session.supervisor.shut_down(), force);
        assert!(started.elapsed() < PATIENCE);
        assert!(processes_of(&session).is_empty());
    });
}

#[test]
fn the_last_output_is_still_there_in_the_next_session() {
    block_on(async {
        let session = Session::new().await;
        let (details, _) = server("API", "--print hello");
        let id = session.add(details).await;
        session.start(&id).await;
        session.wait_for(&id, Running).await;
        session.stop(&id).await;

        let next = session.next().await;
        let received = Arc::new(Mutex::new(Vec::new()));
        let lines = Arc::clone(&received);
        let send = move |batch: agentdesk_lib::process::logs::LogBatch| {
            lines.lock().unwrap().extend(batch.lines);
        };
        let (database, supervisor) = (&next.database, &next.supervisor);
        let viewer = services::follow_log(database, supervisor, id, send)
            .await
            .unwrap();
        eventually("the old output arrives", async || {
            (*received.lock().unwrap() == ["hello"]).then_some(())
        })
        .await;
        supervisor.unfollow_log(viewer);
    });
}

#[test]
fn logs_of_unknown_services_are_refused() {
    block_on(async {
        let session = Session::new().await;
        let (database, supervisor) = (&session.database, &session.supervisor);
        for id in ["unknown", "../../etc"] {
            let result = services::search_log(database, supervisor, id.into(), "root".into()).await;
            assert!(matches!(result, Err(services::ServiceError::NotFound)));
        }
    });
}
