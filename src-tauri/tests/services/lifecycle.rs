use std::fs;
use std::time::Instant;

use agentdesk_lib::application::{profiles, projects, services};
use agentdesk_lib::domain::process::ServiceState::{Running, Starting, Stopped, Stopping};
use agentdesk_lib::domain::profile::ProfileDetails;
use agentdesk_lib::process::containment::{Containment, Group};

use super::*;

/// The acceptance test of the phase: a frontend that needs a backend.
#[test]
fn a_frontend_and_a_backend_run_individually_and_together() {
    block_on(async {
        let session = Session::new().await;
        let (backend, backend_port) = server("API", "--print 'api ready' --delay 0.3");
        let api = session.add(backend).await;
        let (mut frontend, frontend_port) = server("Web", "--print 'web ready'");
        frontend.depends_on = vec![api.clone()];
        let web = session.add(frontend).await;

        // Individually: only the backend.
        session.start(&api).await;
        let status = session.wait_for(&api, Running).await;
        assert_eq!(status.ports, [backend_port]);
        assert_eq!(session.state(&web).await, Stopped);
        assert_eq!(session.log(&api).await, ["api ready"]);
        session.stop(&api).await;
        assert_eq!(session.states(&api), [Starting, Running, Stopping, Stopped]);
        assert!(!session.status(&api).await.forced);

        // Together: the frontend waits for the backend.
        let workspace = session.workspace().await;
        let (database, supervisor) = (&session.database, &session.supervisor);
        session.history.lock().unwrap().clear();
        services::start_workspace(database, supervisor, workspace.clone(), None)
            .await
            .unwrap();
        let status = session.wait_for(&web, Running).await;
        assert_eq!(status.ports, [frontend_port]);
        let first_running = |id: &str| {
            let history = session.history.lock().unwrap();
            let mut positions = history.iter();
            positions.position(|status| status.service_id == id && status.state == Running)
        };
        assert!(first_running(&api) < first_running(&web));
        assert_eq!(processes_of(&session).len(), 2);

        // One can stop without the other, and be started again.
        session.stop(&web).await;
        assert_eq!(session.state(&api).await, Running);
        session.start(&web).await;
        session.wait_for(&web, Running).await;

        session.history.lock().unwrap().clear();
        services::stop_workspace(database, supervisor, workspace)
            .await
            .unwrap();
        let stopped: Vec<_> = {
            let history = session.history.lock().unwrap();
            let stopped = history.iter().filter(|status| status.state == Stopped);
            stopped.map(|status| status.service_id.clone()).collect()
        };
        assert_eq!(stopped, [web, api], "the frontend stops first");
        assert!(processes_of(&session).is_empty());
    });
}

async fn no_process_survives(containment: Containment) {
    let session = Session::with(containment).await;
    let (details, _) = server("API", "--detach child.pid");
    let id = session.add(details).await;
    session.start(&id).await;
    session.wait_for(&id, Running).await;
    let child = fs::read_to_string(session.project.join("child.pid")).unwrap();
    assert!(is_running(&child));

    session.stop(&id).await;
    assert!(!is_running(&child), "the detached child survived");
    assert!(processes_of(&session).is_empty());
    // The child ignores the request to end.
    assert!(session.status(&id).await.forced);
}

#[test]
fn no_process_survives_a_stop_even_if_it_detached() {
    block_on(async {
        let detected = Containment::detect().await;
        assert!(
            matches!(detected, Containment::Scope { .. }),
            "this machine has no systemd user session, so scopes were not tested"
        );
        no_process_survives(detected).await;
    });
}

#[test]
fn no_process_survives_without_scopes_either() {
    block_on(no_process_survives(Containment::Marker));
}

#[test]
fn a_detached_process_that_cooperates_is_not_killed() {
    block_on(async {
        let session = Session::new().await;
        let mut details = command("Daemon", "bash -c 'setsid sleep 300 & sleep 300'");
        details.stop_timeout_ms = 60_000;
        let id = session.add(details).await;
        session.start(&id).await;
        session.wait_for(&id, Running).await;
        let started = Instant::now();
        session.stop(&id).await;
        assert!(started.elapsed() < PATIENCE);
        assert!(!session.status(&id).await.forced);
        assert!(processes_of(&session).is_empty());
    });
}

#[test]
fn a_program_that_continues_in_the_background_is_still_running() {
    block_on(async {
        let session = Session::new().await;
        let id = session
            .add(command("Daemon", "bash -c 'sleep 300 & disown; exit 0'"))
            .await;
        session.start(&id).await;
        session.wait_for(&id, Running).await;
        session.stop(&id).await;
        assert_eq!(session.state(&id).await, Stopped);
        assert!(processes_of(&session).is_empty());
    });
}

#[test]
fn a_stop_can_be_forced_while_it_waits() {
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
            session.supervisor.stop(&id, StopRequest::Force).await;
        };
        tokio::join!(session.stop(&id), force);
        assert!(started.elapsed() < PATIENCE);
        assert!(session.status(&id).await.forced);
    });
}

#[test]
fn a_service_can_be_stopped_before_it_is_ready() {
    block_on(async {
        let session = Session::new().await;
        let (slow, _) = server("API", "--delay 60");
        let api = session.add(slow).await;
        let (mut waiting, _) = server("Web", "");
        waiting.depends_on = vec![api.clone()];
        let web = session.add(waiting).await;
        session.start(&web).await;
        // One has a process, and the other one waits for it.
        session.stop(&web).await;
        assert_eq!(session.state(&api).await, Starting);
        session.stop(&api).await;
        assert_eq!(session.states(&web), [Starting, Stopping, Stopped]);
        assert_eq!(session.states(&api), [Starting, Stopping, Stopped]);
        assert!(processes_of(&session).is_empty());
    });
}

/// A scope whose process ends before it was moved there would stay behind, because systemd only
/// removes scopes that become empty.
#[test]
fn a_stop_right_after_the_start_leaves_no_scope_behind() {
    block_on(async {
        let containment = Containment::detect().await;
        let session = Session::with(containment.clone()).await;
        let mut ids = Vec::new();
        for number in 0..10 {
            let (details, _) = server(&format!("API {number}"), "--delay 60");
            ids.push(session.add(details).await);
        }
        for (id, delay) in ids.iter().zip((0..).step_by(3)) {
            session.start(id).await;
            // Reaches different moments of the start.
            tokio::time::sleep(Duration::from_millis(delay)).await;
            session.stop(id).await;
        }
        assert!(processes_of(&session).is_empty());
        for id in &ids {
            for run_id in session.run_ids(id) {
                let Group::Cgroup(scope) = containment.group(&run_id) else {
                    return;
                };
                eventually("the scope is removed", async || {
                    (!scope.exists()).then_some(())
                })
                .await;
            }
        }
    });
}

#[test]
fn starting_and_stopping_twice_changes_nothing() {
    block_on(async {
        let session = Session::new().await;
        let (details, _) = server("API", "");
        let id = session.add(details).await;
        session.stop(&id).await;
        session.start(&id).await;
        session.start(&id).await;
        session.wait_for(&id, Running).await;
        session.start(&id).await;
        assert_eq!(processes_of(&session).len(), 1);
        session.stop(&id).await;
        session.stop(&id).await;
        assert_eq!(session.states(&id), [Starting, Running, Stopping, Stopped]);
    });
}

#[test]
fn a_restart_uses_the_new_configuration_and_a_new_log() {
    block_on(async {
        let session = Session::new().await;
        let (details, _) = server("API", "--print old");
        let id = session.add(details).await;
        session.start(&id).await;
        session.wait_for(&id, Running).await;
        let (details, port) = server("API", "--print new");
        services::update(&session.database, id.clone(), details)
            .await
            .unwrap();
        assert_eq!(session.log(&id).await, ["old"]);

        services::restart(&session.database, &session.supervisor, id.clone())
            .await
            .unwrap();
        assert_eq!(session.wait_for(&id, Running).await.ports, [port]);
        assert_eq!(session.log(&id).await, ["new"]);
        session.stop(&id).await;
    });
}

#[test]
fn a_profile_starts_only_its_services() {
    block_on(async {
        let session = Session::new().await;
        let (api, _) = server("API", "");
        let api = session.add(api).await;
        let (web, _) = server("Web", "");
        let web = session.add(web).await;
        let workspace = session.workspace().await;
        let details = ProfileDetails {
            name: "Backend".into(),
            is_default: true,
            service_ids: vec![api.clone()],
        };
        let (database, supervisor) = (&session.database, &session.supervisor);
        let profile = profiles::create(database, workspace.clone(), details)
            .await
            .unwrap();
        services::start_workspace(database, supervisor, workspace, Some(profile))
            .await
            .unwrap();
        session.wait_for(&api, Running).await;
        assert_eq!(session.state(&web).await, Stopped);
        session.stop(&api).await;
    });
}

#[test]
fn what_is_running_cannot_be_deleted() {
    block_on(async {
        let session = Session::new().await;
        let (details, _) = server("API", "");
        let id = session.add(details).await;
        session.start(&id).await;
        session.wait_for(&id, Running).await;
        let (database, supervisor) = (&session.database, &session.supervisor);
        let project = session.project_id.clone();
        let deletion = services::delete(database, supervisor, id.clone()).await;
        assert!(matches!(deletion, Err(services::ServiceError::Active)));
        let removal =
            projects::remove(database, supervisor, &session.sessions(), project.clone()).await;
        assert!(matches!(
            removal,
            Err(projects::ProjectError::ServicesActive)
        ));

        session.stop(&id).await;
        services::delete(database, supervisor, id).await.unwrap();
        projects::remove(database, supervisor, &session.sessions(), project)
            .await
            .unwrap();
        let logs = session.database_directory().join("logs");
        assert_eq!(fs::read_dir(logs).unwrap().count(), 0);
    });
}

impl Session {
    fn database_directory(&self) -> PathBuf {
        self.directory.path().join("data")
    }
}
