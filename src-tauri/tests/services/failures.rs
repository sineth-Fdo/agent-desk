use std::fs;
use std::net::TcpListener;

use agentdesk_lib::domain::process::FailureReason;
use agentdesk_lib::domain::process::ServiceState::{Failed, Running, Starting, Stopping};
use agentdesk_lib::domain::service::{EnvSource, EnvVariable};

use super::*;

#[test]
fn a_service_that_ends_by_itself_has_failed() {
    block_on(async {
        let session = Session::new().await;
        let id = session.add(fixture("API", "--print bye --exit 3")).await;
        session.start(&id).await;
        let (reason, message) = session.failure(&id).await;
        assert_eq!(reason, FailureReason::Exited);
        assert!(message.contains("exit code 3"), "{message}");
        assert_eq!(session.states(&id), [Starting, Failed]);
        // The last output explains the failure.
        assert_eq!(session.log(&id).await, ["bye"]);

        let id = session.add(command("Killed", "bash -c 'kill -9 $$'")).await;
        session.start(&id).await;
        assert_eq!(session.failure(&id).await.0, FailureReason::Signaled);
    });
}

#[test]
fn nothing_is_left_behind_by_a_service_that_crashed() {
    block_on(async {
        let session = Session::new().await;
        let id = session
            .add(fixture("API", "--detach child.pid --exit 1"))
            .await;
        session.start(&id).await;
        assert_eq!(session.failure(&id).await.0, FailureReason::Exited);
        assert_eq!(session.states(&id), [Starting, Stopping, Failed]);
        let child = fs::read_to_string(session.project.join("child.pid")).unwrap();
        assert!(!is_running(&child));
        assert!(processes_of(&session).is_empty());
    });
}

#[test]
fn a_used_port_is_reported_and_its_owner_is_left_alone() {
    block_on(async {
        let session = Session::new().await;
        let (details, port) = server("API", "");
        let id = session.add(details).await;
        let owner = TcpListener::bind(("127.0.0.1", port)).unwrap();
        session.start(&id).await;
        let (reason, message) = session.failure(&id).await;
        assert_eq!(reason, FailureReason::PortInUse);
        let this = format!("process {}", std::process::id());
        assert!(message.contains(&this), "{message}");
        assert!(processes_of(&session).is_empty());

        drop(owner);
        session.start(&id).await;
        session.wait_for(&id, Running).await;
        session.stop(&id).await;
    });
}

#[test]
fn a_service_on_another_port_is_not_ready() {
    block_on(async {
        let session = Session::new().await;
        let (mut details, actual) = server("API", "");
        details.expected_port = Some(free_port());
        details.startup_timeout_ms = 1_000;
        let id = session.add(details).await;
        session.start(&id).await;
        let (reason, message) = session.failure(&id).await;
        assert_eq!(reason, FailureReason::StartupTimeout);
        assert!(
            message.contains(&format!("port {actual} instead")),
            "{message}"
        );
        assert!(processes_of(&session).is_empty());
    });
}

/// Such as a container, whose port is opened by Docker.
#[test]
fn a_port_that_someone_else_opened_is_explained() {
    block_on(async {
        let session = Session::new().await;
        let mut details = command("Container", "sleep 300");
        let port = free_port();
        details.expected_port = Some(port);
        details.startup_timeout_ms = 1_500;
        let id = session.add(details).await;
        session.start(&id).await;
        eventually("the process runs", async || {
            (!processes_of(&session).is_empty()).then_some(())
        })
        .await;
        let _owner = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let (reason, message) = session.failure(&id).await;
        assert_eq!(reason, FailureReason::StartupTimeout);
        let this = format!("process {}", std::process::id());
        assert!(message.contains(&this), "{message}");
        assert!(processes_of(&session).is_empty());
    });
}

#[test]
fn a_failed_dependency_stops_only_what_needs_it() {
    block_on(async {
        let session = Session::new().await;
        let broken = session.add(fixture("Broken", "--exit 1")).await;
        let (mut dependent, _) = server("Dependent", "");
        dependent.depends_on = vec![broken.clone()];
        let dependent = session.add(dependent).await;
        let (unrelated, _) = server("Unrelated", "");
        let unrelated = session.add(unrelated).await;
        let workspace = session.workspace().await;
        services::start_workspace(&session.database, &session.supervisor, workspace, None)
            .await
            .unwrap();
        let (reason, message) = session.failure(&dependent).await;
        assert_eq!(reason, FailureReason::DependencyFailed);
        assert!(message.contains("Broken"), "{message}");
        session.wait_for(&unrelated, Running).await;
        session.stop(&unrelated).await;
    });
}

#[test]
fn a_start_that_cannot_work_says_why() {
    block_on(async {
        let session = Session::new().await;
        let mut missing_variable = fixture("Variable", "");
        missing_variable.env = vec![variable("TOKEN", EnvSource::Inherit, "AGENTDESK_ABSENT")];
        let mut missing_directory = fixture("Directory", "");
        missing_directory.working_subdir = "absent".into();
        let mut missing_file = fixture("File", "");
        missing_file.env_file = Some(".env".into());
        let cases = [
            (command("Program", "absent-program dev"), "absent-program"),
            (missing_variable, "AGENTDESK_ABSENT"),
            (missing_directory, "shop/absent"),
            (missing_file, ".env"),
        ];
        for (details, expected) in cases {
            let id = session.add(details).await;
            session.start(&id).await;
            let (reason, message) = session.failure(&id).await;
            assert_eq!(reason, FailureReason::SpawnError);
            assert!(message.contains(expected), "{message}");
        }
    });
}

fn variable(name: &str, source: EnvSource, value: &str) -> EnvVariable {
    EnvVariable {
        name: name.into(),
        source,
        value: value.into(),
    }
}

#[test]
fn variables_come_from_the_service_then_its_file_then_the_login_environment() {
    block_on(async {
        let session = Session::new().await;
        fs::write(
            session.project.join(".env"),
            "A=file\nB=file\nC=${HOME}/pa$word\n",
        )
        .unwrap();
        let home = std::env::var("HOME").unwrap();
        let expected = [
            ("A", "service"),
            ("B", "file"),
            ("C", &format!("{home}/pa$word")),
            ("HOME", &home),
            ("COPIED", &home),
            // Arguments and values are never interpreted.
            ("RAW", "$HOME `id`"),
        ];
        for (name, value) in expected {
            let mut details = fixture(name, &format!("--print-env {name} --print '$HOME'"));
            details.env_file = Some(".env".into());
            details.env = vec![
                variable("A", EnvSource::Literal, "service"),
                variable("COPIED", EnvSource::Inherit, "HOME"),
                variable("RAW", EnvSource::Literal, "$HOME `id`"),
            ];
            let id = session.add(details).await;
            session.start(&id).await;
            let log = eventually("the output", async || {
                Some(session.log(&id).await).filter(|log| log.len() == 2)
            })
            .await;
            assert_eq!(log, [format!("{name}={value}"), "$HOME".to_owned()]);
            session.supervisor.stop(&id, StopRequest::Force).await;
        }
    });
}
