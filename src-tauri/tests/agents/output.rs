//! Reads output that was recorded with the real program.

use agentdesk_lib::agents::claude_code::ClaudeCode;
use agentdesk_lib::agents::{Account, AgentEvent, AgentRuntime, VersionSupport};
use agentdesk_lib::domain::agent::PermissionMode;
use agentdesk_lib::domain::session::{Activity, Decision, RunError, RunErrorCode, RunRequest};
use serde_json::{Value, json};

fn events(recording: &str) -> Vec<AgentEvent> {
    let lines = recording.lines();
    lines.flat_map(|line| ClaudeCode.parse_line(line)).collect()
}

fn steps(events: &[AgentEvent]) -> Vec<String> {
    let steps = events.iter().filter_map(|event| match event {
        AgentEvent::Activity(step) => Some(step),
        _ => None,
    });
    steps
        .map(|step| match step {
            Activity::Text { text, .. } => format!("text: {text}"),
            Activity::ToolStarted { tool, summary, .. } => format!("{tool}: {summary}"),
            Activity::ToolFinished { failed, .. } => format!("failed: {failed}"),
            Activity::Notice { text } => format!("notice: {text}"),
        })
        .collect()
}

fn error(events: &[AgentEvent]) -> Option<RunError> {
    match events.last() {
        Some(AgentEvent::Finished(finished)) => finished.error.clone(),
        other => panic!("the last event is {other:?}"),
    }
}

#[test]
fn a_run_with_a_command() {
    let events = events(include_str!("../fixtures/claude/allowed.jsonl"));
    let Some(AgentEvent::Started(info)) = events.first() else {
        panic!("{events:?}");
    };
    assert_eq!(
        (&*info.model, &*info.version, &*info.permission_mode),
        ("claude-haiku-5-5", "2.1.351", "default")
    );
    let answer = "Done. I ran `touch approved.txt` and it completed with no output.";
    let said = format!("text: {answer}");
    assert_eq!(
        steps(&events),
        ["Bash: touch approved.txt", "failed: false", &said]
    );
    let Some(AgentEvent::Finished(finished)) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(finished.text.as_deref(), Some(answer));
    assert_eq!(finished.error, None);
    assert!(finished.cost_usd.unwrap() > 0.0);
}

#[test]
fn a_denied_command_is_a_failed_step_of_a_successful_run() {
    let events = events(include_str!("../fixtures/claude/denied.jsonl"));
    assert_eq!(
        steps(&events)[..2],
        ["Bash: touch denied.txt", "failed: true"]
    );
    assert_eq!(error(&events), None);
}

#[test]
fn file_tools_are_described_by_the_file() {
    let events = events(include_str!("../fixtures/claude/edited.jsonl"));
    let steps = steps(&events);
    assert!(
        steps.contains(&"Read: /code/shop/note.txt".into()),
        "{steps:?}"
    );
    assert!(
        steps.contains(&"Edit: /code/shop/note.txt".into()),
        "{steps:?}"
    );
}

#[test]
fn problems_are_told_apart() {
    let interrupted = events(include_str!("../fixtures/claude/interrupted.jsonl"));
    let problem = error(&interrupted).unwrap();
    assert_eq!(problem.code, RunErrorCode::AgentError);
    assert!(!problem.message.contains("ede_diagnostic"), "{problem:?}");

    // The run reports "success", although nothing was done.
    let model = events(include_str!("../fixtures/claude/unknown_model.jsonl"));
    let problem = error(&model).unwrap();
    assert_eq!(problem.code, RunErrorCode::AgentError);
    assert!(problem.message.contains("no-such-model"), "{problem:?}");
    assert_eq!(steps(&model), Vec::<String>::new());

    let unknown = events(include_str!(
        "../fixtures/claude/unknown_conversation.jsonl"
    ));
    assert_eq!(
        error(&unknown).unwrap().code,
        RunErrorCode::ConversationNotFound
    );

    let signed_out = events(include_str!("../fixtures/claude/signed_out.jsonl"));
    assert!(signed_out.contains(&AgentEvent::Problem(RunErrorCode::SignInRequired)));
}

#[test]
fn what_is_not_understood_is_ignored() {
    for line in [
        "",
        "not json",
        "[]",
        "7",
        r#"{"type":"new"}"#,
        r#"{"type":"assistant"}"#,
    ] {
        assert_eq!(ClaudeCode.parse_line(line), [], "{line}");
    }
}

#[test]
fn a_subagent_is_shown_below_the_call_that_started_it() {
    let message = json!({
        "type": "assistant",
        "parent_tool_use_id": "call-1",
        "message": { "content": [{ "type": "text", "text": "Hello" }] },
    });
    assert_eq!(
        ClaudeCode.parse_line(&message.to_string()),
        [AgentEvent::Activity(Activity::Text {
            text: "Hello".into(),
            parent: Some("call-1".into())
        })]
    );
}

#[test]
fn versions_are_compared_by_number() {
    let support = |text: &str| ClaudeCode.parse_version(text).map(|v| v.support);
    assert_eq!(
        support("2.1.351 (Claude Code)\n"),
        Some(VersionSupport::Supported)
    );
    assert_eq!(support("2.1.295"), Some(VersionSupport::Supported));
    assert_eq!(support("2.1.1000"), Some(VersionSupport::Newer));
    assert_eq!(support("2.1.99"), Some(VersionSupport::Older));
    for text in ["", "Claude Code", "2.1"] {
        assert_eq!(support(text), None, "{text}");
    }
}

#[test]
fn only_the_sign_in_itself_is_kept_from_the_account() {
    let output = json!({ "loggedIn": true, "authMethod": "claude.ai", "email": "me@example.com" });
    let account = ClaudeCode.parse_account(&output.to_string()).unwrap();
    assert_eq!(
        account,
        Account {
            signed_in: true,
            method: Some("claude.ai".into())
        }
    );
    assert!(!format!("{account:?}").contains("example.com"));
    let output = json!({ "loggedIn": false, "authMethod": "none" });
    let account = ClaudeCode.parse_account(&output.to_string()).unwrap();
    assert_eq!((account.signed_in, account.method), (false, None));
    assert_eq!(ClaudeCode.parse_account("Error"), None);
}

fn request() -> RunRequest {
    RunRequest {
        conversation_id: "7a1c".into(),
        resume: false,
        prompt: "Fix it".into(),
        model: None,
        instructions: String::new(),
        permission_mode: PermissionMode::Default,
        trusted: false,
    }
}

/// The value after an option.
fn option<'a>(arguments: &'a [String], name: &str) -> Option<&'a str> {
    let at = arguments.iter().position(|argument| argument == name)?;
    Some(&arguments[at + 1])
}

#[test]
fn a_run_gets_only_what_the_user_agreed_to() {
    let bridge = ["/bin/agentdesk", "--hook-bridge", "/run/a.sock", "run-1"].map(str::to_owned);
    let command = ClaudeCode.build_run(&request(), &bridge);
    let arguments = &command.arguments;
    assert_eq!(option(arguments, "--session-id"), Some("7a1c"));
    assert_eq!(option(arguments, "--setting-sources"), Some("user"));
    assert_eq!(option(arguments, "--permission-mode"), Some("default"));
    // Other users can see arguments.
    assert_eq!(command.input, "Fix it");
    assert!(!arguments.iter().any(|argument| argument.contains("Fix it")));
    let settings: Value = serde_json::from_str(option(arguments, "--settings").unwrap()).unwrap();
    let hook = &settings["hooks"]["PermissionRequest"][0]["hooks"][0];
    assert_eq!(hook["command"], "/bin/agentdesk");
    assert_eq!(
        hook["args"],
        json!(["--hook-bridge", "/run/a.sock", "run-1"])
    );
    assert_eq!(hook["onFailure"], "block");

    let command = ClaudeCode.build_run(
        &RunRequest {
            resume: true,
            model: Some("haiku".into()),
            instructions: "--bare\nBe brief.".into(),
            permission_mode: PermissionMode::Plan,
            trusted: true,
            ..request()
        },
        &bridge,
    );
    let arguments = &command.arguments;
    assert_eq!(option(arguments, "--resume"), Some("7a1c"));
    assert_eq!(option(arguments, "--session-id"), None);
    assert_eq!(
        option(arguments, "--setting-sources"),
        Some("user,project,local")
    );
    assert_eq!(option(arguments, "--permission-mode"), Some("plan"));
    assert!(arguments.contains(&"--model=haiku".to_owned()));
    // One argument, so that it cannot add options of its own.
    assert!(arguments.contains(&"--append-system-prompt=--bare\nBe brief.".to_owned()));
}

#[test]
fn a_permission_request_shows_everything() {
    let call = |request: Value| ClaudeCode.parse_approval(&request).unwrap();
    let bash = call(json!({
        "tool_name": "Bash",
        "tool_input": {
            "command": "ls\nrm -rf \u{202e}x",
            "description": "List files",
            "dangerouslyDisableSandbox": true,
        },
    }));
    assert_eq!((&*bash.tool, &*bash.summary), ("Bash", "ls \u{2026}"));
    assert!(
        bash.detail.starts_with("ls\nrm -rf \\u{202e}x\n"),
        "{}",
        bash.detail
    );
    assert!(bash.detail.contains("dangerouslyDisableSandbox: true"));
    assert!(bash.detail.contains("description: List files"));

    let edit = call(json!({
        "tool_name": "Edit",
        "tool_input": { "file_path": "/a.txt", "old_string": "x", "new_string": "y\nz" },
    }));
    assert_eq!(edit.summary, "/a.txt");
    assert!(edit.detail.contains("new_string:\ny\nz"), "{}", edit.detail);

    let unknown = call(json!({ "tool_name": "mcp__db__query", "tool_input": { "sql": ["a", 1] } }));
    assert_eq!(unknown.summary, "");
    assert!(unknown.detail.contains("\"a\""));
    assert!(!unknown.truncated);

    let long =
        call(json!({ "tool_name": "Write", "tool_input": { "content": "a".repeat(99_999) } }));
    assert!(long.truncated);

    assert!(
        ClaudeCode
            .parse_approval(&json!({ "tool_input": {} }))
            .is_none()
    );
}

#[test]
fn decisions_have_the_documented_form() {
    let answer =
        |decision| -> Value { serde_json::from_str(&ClaudeCode.answer(decision)).unwrap() };
    assert_eq!(
        answer(Decision::Allow),
        json!({ "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": { "behavior": "allow" },
        }})
    );
    let denied = answer(Decision::Deny);
    assert_eq!(denied["hookSpecificOutput"]["decision"]["behavior"], "deny");
}
