use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::process::Stdio;
use std::time::Instant;

use agentdesk_lib::agents::VersionSupport;
use agentdesk_lib::agents::sessions::StartError;
use agentdesk_lib::application::agents::AgentError;
use agentdesk_lib::application::projects::ProjectError;
use agentdesk_lib::application::sessions::SessionError;
use agentdesk_lib::domain::session::SessionState::{
    AwaitingApproval, Failed, Idle, Running, Stopping, Unknown,
};
use agentdesk_lib::domain::session::{Activity, Approval, Decision, RunErrorCode};
use agentdesk_lib::infrastructure::database::sessions::{self as store, OpenRun};
use agentdesk_lib::process::supervisor::Supervisor;
use serde_json::Value;

use super::*;

async fn approval(desk: &Desk, id: &str) -> Approval {
    let mut approvals = desk.wait_for(id, AwaitingApproval).await.approvals;
    assert_eq!(approvals.len(), 1);
    approvals.remove(0)
}

async fn decisions(desk: &Desk) -> Vec<(String, String)> {
    desk.database
        .call(|connection| {
            let mut statement = connection
                .prepare("SELECT summary, decision FROM approvals ORDER BY requested_at, id")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await
        .unwrap()
}

async fn listed(desk: &Desk) -> Vec<String> {
    let sessions = sessions::list(&desk.database).await.unwrap();
    sessions.into_iter().map(|session| session.id).collect()
}

fn boot_id() -> String {
    agentdesk_lib::process::managed::boot_id()
}

#[test]
fn a_prompt_is_answered_and_the_session_goes_on_after_a_restart() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("remember the blue house").await;
        assert_eq!(desk.result(&id).await, "You said: remember the blue house");
        assert_eq!(desk.states(&id), [Running, Idle]);
        let status = desk.status(&id).await;
        assert_eq!(status.runtime.unwrap().version, "2.1.351");

        let next = desk.next().await;
        assert_eq!(next.status(&id).await.state, Idle);
        let [session] = &sessions::list(&next.database).await.unwrap()[..] else {
            panic!();
        };
        assert_eq!(session.title, "remember the blue house");
        assert_eq!(session.last_outcome, Some(RunOutcome::Completed));
        next.prompt(&id, "recall").await.unwrap();
        assert_eq!(next.result(&id).await, "remember the blue house | recall");
        assert_eq!(next.runs(&id).await.len(), 2);
        assert!(next.processes().is_empty());
    });
}

#[test]
fn several_sessions_run_at_once_and_one_can_be_stopped_alone() {
    block_on(async {
        let desk = Desk::new().await;
        let mut ids = Vec::new();
        for prompt in ["work on a", "work on b", "run touch c"] {
            ids.push(desk.create(prompt).await);
        }
        for id in &ids {
            desk.wait_until_started(id).await;
        }
        desk.wait_for(&ids[2], AwaitingApproval).await;

        desk.stop(&ids[0]).await;
        assert_eq!(desk.states(&ids[0]), [Running, Stopping, Idle]);
        let run = desk.runs(&ids[0]).await.pop().unwrap();
        assert_eq!((run.outcome, run.error), (Some(RunOutcome::Stopped), None));
        assert_eq!(desk.status(&ids[1]).await.state, Running);
        assert_eq!(desk.status(&ids[2]).await.state, AwaitingApproval);
        assert_eq!(listed(&desk).await, [&*ids[2], &*ids[1], &*ids[0]]);

        // The stopped session can go on.
        desk.prompt(&ids[0], "recall").await.unwrap();
        assert_eq!(listed(&desk).await, [&*ids[0], &*ids[2], &*ids[1]]);
        assert_eq!(desk.result(&ids[0]).await, "work on a | recall");

        desk.stop(&ids[1]).await;
        desk.stop(&ids[2]).await;
        assert!(desk.processes().is_empty(), "{:?}", desk.processes());
        assert!(!desk.exists("c"));
        assert_eq!(
            decisions(&desk).await,
            [("touch c".into(), "expired".into())]
        );
    });
}

#[test]
fn a_command_runs_only_if_the_user_allows_it() {
    block_on(async {
        let desk = Desk::new().await;
        for (decision, file) in [(Decision::Allow, "yes"), (Decision::Deny, "no")] {
            let id = desk.create(&format!("run touch {file}")).await;
            let request = approval(&desk, &id).await;
            assert_eq!(request.tool, "Bash");
            assert_eq!(request.summary, format!("touch {file}"));
            assert!(request.detail.contains("description: Test"));
            assert!(!desk.exists(file));

            sessions::decide(&desk.sessions, &request.id, decision).unwrap();
            // It counts once.
            assert!(matches!(
                sessions::decide(&desk.sessions, &request.id, Decision::Allow),
                Err(SessionError::AlreadyDecided)
            ));
            let allowed = decision == Decision::Allow;
            let answer = if allowed {
                "done"
            } else {
                "The user denied this."
            };
            assert_eq!(desk.result(&id).await, answer);
            assert_eq!(desk.exists(file), allowed);
            assert_eq!(desk.states(&id), [Running, AwaitingApproval, Running, Idle]);
        }
        let expected = [("touch yes", "allowed"), ("touch no", "denied")];
        assert_eq!(
            decisions(&desk).await,
            expected.map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
    });
}

#[test]
fn nobody_else_can_ask_or_decide_through_the_socket() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("run touch file").await;
        let request = approval(&desk, &id).await;
        let run_id = desk.runs(&id).await[0].id.clone();
        let mut socket = desk.directory.path().join("run/approvals.sock");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&socket), 0o600);
        assert_eq!(mode(socket.parent().unwrap()), 0o700);

        // This process knows the run, but is not part of it.
        let messages = [
            format!(r#"{{"runId":"{run_id}","request":{{"tool_name":"Bash"}}}}"#),
            format!(r#"{{"id":"{}","decision":"allow"}}"#, request.id),
            "nonsense".to_owned(),
        ];
        for message in messages {
            let answer = tokio::task::spawn_blocking(move || {
                let mut stream = UnixStream::connect(&socket).unwrap();
                stream.write_all(message.as_bytes()).unwrap();
                stream.write_all(b"\n").unwrap();
                let mut answer = String::new();
                stream.read_to_string(&mut answer).unwrap();
                (answer, socket)
            });
            let (answer, returned) = answer.await.unwrap();
            assert_eq!(answer, "");
            socket = returned;
        }
        let status = desk.status(&id).await;
        assert_eq!(
            (status.state, status.approvals),
            (AwaitingApproval, vec![request])
        );
        desk.stop(&id).await;
        assert!(!desk.exists("file"));
    });
}

#[test]
fn an_agent_that_ignores_requests_to_end_is_killed() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("stubborn").await;
        desk.wait_until_started(&id).await;
        let begin = Instant::now();
        let stop = desk.stop(&id);
        let force = async {
            desk.wait_for(&id, Stopping).await;
            desk.sessions.stop(&id, StopRequest::Force).await;
        };
        tokio::join!(stop, force);
        assert!(begin.elapsed() < Duration::from_secs(4));
        assert_eq!(desk.runs(&id).await[0].outcome, Some(RunOutcome::Stopped));
        assert!(desk.processes().is_empty());
    });
}

#[test]
fn nothing_that_an_agent_started_outlives_its_run() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("leave").await;
        assert_eq!(desk.result(&id).await, "Left something running.");
        assert!(desk.processes().is_empty(), "{:?}", desk.processes());
    });
}

#[test]
fn failures_say_what_happened() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("crash").await;
        let run = desk.finished(&id).await;
        let error = run.error.unwrap();
        assert_eq!(run.outcome, Some(RunOutcome::Failed));
        assert_eq!(error.code, RunErrorCode::Exited);
        assert!(error.message.contains("exit code 3"), "{}", error.message);
        assert!(
            error.message.contains("Something broke."),
            "{}",
            error.message
        );
        assert_eq!(desk.status(&id).await.state, Failed);

        // The conversation exists although its first run failed, so it must be resumed.
        desk.prompt(&id, "recall").await.unwrap();
        assert_eq!(desk.result(&id).await, "crash | recall");
        assert_eq!(desk.status(&id).await.error, None);

        // Claude Code deletes conversations after some time.
        for file in fs::read_dir(desk.home()).unwrap() {
            fs::remove_file(file.unwrap().path()).unwrap();
        }
        desk.prompt(&id, "recall").await.unwrap();
        let error = desk.finished(&id).await.error.unwrap();
        assert_eq!(error.code, RunErrorCode::ConversationNotFound);

        fs::remove_file(desk.directory.path().join("bin/claude")).unwrap();
        let only_fake = desk.directory.path().join("bin");
        let mut environment = Environment::inherited(None);
        environment
            .variables
            .insert("PATH".into(), only_fake.into());
        let sessions = Sessions::new(
            desk.database.clone(),
            Arc::new(Host::with(Containment::Marker, environment)),
            Arc::new(ClaudeCode),
            "/agentdesk".into(),
            desk.directory.path().join("run-2"),
            Arc::new(|_: &_| ()),
        );
        let other = Desk { sessions, ..desk };
        assert_eq!(other.sessions.runtime_status().await.program, None);
        assert!(!other.sessions.open_sign_in().await);
        other.prompt(&id, "recall").await.unwrap();
        let error = other.finished(&id).await.error.unwrap();
        assert_eq!(error.code, RunErrorCode::NotInstalled);
    });
}

#[test]
fn an_active_session_accepts_nothing_else() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("work").await;
        assert!(matches!(
            desk.prompt(&id, "more").await,
            Err(SessionError::Start(StartError::Active))
        ));
        let deletion = sessions::delete(&desk.database, &desk.sessions, id.clone()).await;
        assert!(matches!(deletion, Err(SessionError::Active)));
        let agent = desk.agent_id.clone();
        let deletion = agents::delete(&desk.database, &desk.sessions, agent).await;
        assert!(matches!(deletion, Err(AgentError::Active)));
        let supervisor = Supervisor::new(
            desk.database.clone(),
            Arc::new(Host::with(
                Containment::Marker,
                Environment::inherited(None),
            )),
            desk.directory.path().join("logs"),
            Arc::new(|_: &_| ()),
        );
        let remove = async || {
            let id = desk.project_id.clone();
            projects::remove(&desk.database, &supervisor, &desk.sessions, id).await
        };
        assert!(matches!(remove().await, Err(ProjectError::SessionsActive)));
        assert_eq!(desk.runs(&id).await.len(), 1);

        desk.stop(&id).await;
        remove().await.unwrap();
        assert!(sessions::list(&desk.database).await.unwrap().is_empty());
        assert!(matches!(
            desk.prompt(&id, "more").await,
            Err(SessionError::ProjectRemoved)
        ));
    });
}

#[test]
fn a_deleted_agent_leaves_its_sessions_as_a_record() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("hello").await;
        desk.result(&id).await;
        let agent = desk.agent_id.clone();
        agents::delete(&desk.database, &desk.sessions, agent)
            .await
            .unwrap();
        assert!(agents::list(&desk.database).await.unwrap().is_empty());
        assert!(sessions::list(&desk.database).await.unwrap()[0].agent_deleted);
        assert!(matches!(
            desk.prompt(&id, "more").await,
            Err(SessionError::AgentDeleted)
        ));
        // Its name is free again.
        agents::create(&desk.database, details("Backend Developer"))
            .await
            .unwrap();

        sessions::delete(&desk.database, &desk.sessions, id.clone())
            .await
            .unwrap();
        assert!(sessions::list(&desk.database).await.unwrap().is_empty());
        assert!(desk.runs(&id).await.is_empty());
    });
}

#[test]
fn settings_of_the_agent_and_the_project_reach_the_runtime() {
    block_on(async {
        let desk = Desk::new().await;
        fs::write(
            desk.project.join(".mcp.json"),
            r#"{"mcpServers":{"db":{"command":"x"}}}"#,
        )
        .unwrap();
        let arguments = || -> Vec<String> {
            let text = fs::read_to_string(desk.home().join("last-arguments")).unwrap();
            serde_json::from_str(&text).unwrap()
        };
        let id = desk.create("environment").await;
        let variables: Value = serde_json::from_str(&desk.result(&id).await).unwrap();
        // AgentDesk can itself be started from a terminal of Claude Code.
        assert_eq!(variables["CLAUDECODE"], Value::Null);
        assert!(arguments().contains(&"user".to_owned()));

        let trust = async || {
            projects::trust(&desk.database, &desk.sessions, desk.project_id.clone())
                .await
                .unwrap()
        };
        assert!(!trust().await.trusted);
        assert_eq!(trust().await.configuration.servers[0].name, "db");
        projects::set_trust(&desk.database, desk.project_id.clone(), true)
            .await
            .unwrap();
        assert!(trust().await.trusted);
        let changed = AgentDetails {
            model: Some("haiku".into()),
            instructions: "Be brief.".into(),
            permission_mode: PermissionMode::AcceptEdits,
            ..details("Backend Developer")
        };
        agents::update(&desk.database, desk.agent_id.clone(), changed)
            .await
            .unwrap();
        desk.prompt(&id, "hello").await.unwrap();
        desk.result(&id).await;
        for expected in [
            "user,project,local",
            "acceptEdits",
            "--model=haiku",
            "--append-system-prompt=Be brief.",
            "--resume",
        ] {
            assert!(arguments().contains(&expected.to_owned()), "{expected}");
        }
    });
}

#[test]
fn the_sign_in_state_is_read_from_the_program() {
    block_on(async {
        let desk = Desk::new().await;
        let status = desk.sessions.runtime_status().await;
        assert_eq!(status.version.as_deref(), Some("2.1.351"));
        assert_eq!(status.support, Some(VersionSupport::Supported));
        let account = status.account.unwrap();
        assert_eq!(
            (account.signed_in, account.method.as_deref()),
            (true, Some("claude.ai"))
        );

        fs::write(desk.home().join("signed-out"), "").unwrap();
        let account = desk.sessions.runtime_status().await.account.unwrap();
        assert!(!account.signed_in);

        // Stands in for the terminal of the desktop.
        let terminal = desk.directory.path().join("bin/xdg-terminal-exec");
        fs::write(&terminal, "#!/bin/sh\nexec \"$@\"\n").unwrap();
        fs::set_permissions(&terminal, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(desk.sessions.open_sign_in().await);
        eventually("the user is signed in", async || {
            let account = desk.sessions.runtime_status().await.account.unwrap();
            account.signed_in.then_some(())
        })
        .await;
    });
}

#[test]
fn viewers_see_what_the_agent_does() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("run true").await;
        let request = approval(&desk, &id).await;
        let seen = Arc::new(Mutex::new(Vec::new()));
        let steps = Arc::clone(&seen);
        let send = move |batch: agentdesk_lib::agents::ActivityBatch| {
            steps.lock().unwrap().extend(batch.steps);
        };
        let viewer = sessions::follow(&desk.database, &desk.sessions, id.clone(), send)
            .await
            .unwrap();
        sessions::decide(&desk.sessions, &request.id, Decision::Allow).unwrap();
        eventually("both steps are seen", async || {
            (seen.lock().unwrap().len() == 2).then_some(())
        })
        .await;
        desk.sessions.unfollow(viewer);
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        assert!(matches!(&seen[0], Activity::ToolStarted { tool, .. } if tool == "Bash"));
        assert!(matches!(
            &seen[1],
            Activity::ToolFinished { failed: false, .. }
        ));
        let unknown = sessions::follow(&desk.database, &desk.sessions, "x".into(), |_| ()).await;
        assert!(matches!(unknown, Err(SessionError::NotFound)));
    });
}

#[test]
fn closing_stops_all_agents_and_refuses_new_ones() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("work").await;
        desk.wait_until_started(&id).await;
        desk.sessions.shut_down().await;
        assert!(!desk.sessions.has_active());
        assert!(desk.processes().is_empty());
        assert_eq!(desk.runs(&id).await[0].outcome, Some(RunOutcome::Stopped));
        assert!(matches!(
            desk.prompt(&id, "more").await,
            Err(SessionError::Start(StartError::Closing))
        ));
    });
}

#[test]
fn an_agent_of_a_crashed_session_is_found_and_can_be_stopped() {
    block_on(async {
        let desk = Desk::new().await;
        let id = desk.create("hello").await;
        desk.result(&id).await;
        let record = async |run: &str, boot_id: String| {
            let run = OpenRun {
                id: run.to_owned(),
                session_id: id.clone(),
                boot_id,
            };
            let begin = move |connection: &mut _| store::begin_run(connection, &run, "lost");
            desk.database.call(begin).await.unwrap();
        };
        // The computer was restarted while it ran.
        record("lost-1", "another-boot".into()).await;
        let next = desk.next().await;
        assert_eq!(next.status(&id).await.state, Idle);
        let run = next.runs(&id).await.pop().unwrap();
        assert_eq!(run.outcome, Some(RunOutcome::Lost));
        assert_eq!(run.error.unwrap().code, RunErrorCode::Lost);

        // AgentDesk was killed, and the agent is still there.
        record("lost-2", boot_id()).await;
        let containment = Containment::detect().await;
        let variables: Vec<_> = std::env::vars_os().collect();
        let mut child = containment
            .command(
                "lost-2",
                Path::new("/usr/bin/sleep"),
                &["300".to_owned()],
                variables.iter().map(|(k, v)| (&**k, &**v)),
            )
            .current_dir(&desk.project)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let group = containment.group("lost-2");
        eventually("it is in its group", async || {
            (!group.is_empty()).then_some(())
        })
        .await;
        let next = desk.next().await;
        assert_eq!(next.status(&id).await.state, Unknown);
        assert!(matches!(
            next.prompt(&id, "more").await,
            Err(SessionError::Start(StartError::LeftOver))
        ));
        // In the test, this process has to collect it. After a real crash, systemd does.
        tokio::join!(next.stop(&id), async { child.wait().await.unwrap() });
        assert_eq!(next.states(&id), [Unknown, Stopping, Failed]);
        assert!(next.processes().is_empty());
        next.prompt(&id, "recall").await.unwrap();
        assert_eq!(next.result(&id).await, "hello | recall");
    });
}
