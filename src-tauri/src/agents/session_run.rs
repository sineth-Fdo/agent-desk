//! One run of an agent, from the prompt until its last process is gone.

use std::os::unix::process::ExitStatusExt;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStderr, ChildStdout};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{sleep, timeout};

use super::sessions::{RunSpec, STOP_STEPS, Shared};
use super::{AgentEvent, Finished, RunCommand, probe};
use crate::domain::session::{RunError, RunErrorCode, RunOutcome};
use crate::domain::text::reveal;
use crate::infrastructure::database::process_runs::Ending;
use crate::infrastructure::database::sessions::{self as store, OpenRun, RunResult};
use crate::infrastructure::database::{DatabaseError, now_ms};
use crate::process::containment::Group;
use crate::process::managed::{Ask, Program, StopRequest, boot_id, is_empty, launch, stop_group};

/// Commands that the agent left running are ended with it.
const CLEAN_UP: [(Ask, Duration); 1] = [(Ask::Terminate, Duration::from_secs(5))];
const LEFT_OVER_INTERVAL: Duration = Duration::from_secs(2);
/// For the rest of the output to arrive once all processes are gone.
const OUTPUT_TIMEOUT: Duration = Duration::from_secs(2);
/// A message contains a whole file at most.
const MAX_LINE_BYTES: usize = 64 * 1024 * 1024;
/// The end of the error output, for a message to the user.
const MAX_ERROR_BYTES: usize = 2_000;

pub(super) async fn run(
    shared: Arc<Shared>,
    spec: RunSpec,
    run_id: String,
    mut stop: watch::Receiver<StopRequest>,
    recorded: oneshot::Sender<Result<(), DatabaseError>>,
) {
    // Recorded first. If AgentDesk is killed right after the start, the next session still finds
    // the process.
    let (row, prompt) = (
        OpenRun {
            id: run_id.clone(),
            session_id: spec.session_id.clone(),
            boot_id: boot_id(),
        },
        spec.request.prompt.clone(),
    );
    let written = shared
        .database
        .call(move |connection| store::begin_run(connection, &row, &prompt))
        .await;
    if let Err(error) = written {
        let problem = "The run could not be recorded in the database.";
        let failure = RunError::new(RunErrorCode::SpawnError, problem);
        shared.end(&spec.session_id, Some(failure));
        let _ = recorded.send(Err(error));
        return;
    }
    let _ = recorded.send(Ok(()));

    let prepared = tokio::select! {
        biased;
        () = stop_requested(&mut stop) => None,
        prepared = prepare(&shared, &spec, &run_id) => Some(prepared),
    };
    let (result, ending) = match prepared {
        None => {
            shared.begin_stop(&spec.session_id);
            (stopped(None), Ending::default())
        }
        Some(Err(error)) => (failed(error), Ending::default()),
        Some(Ok((program, command))) => {
            execute(
                &shared,
                &spec.session_id,
                &run_id,
                program,
                command,
                &mut stop,
            )
            .await
        }
    };
    finish(&shared, &spec.session_id, run_id, result, ending).await;
}

async fn finish(
    shared: &Shared,
    session_id: &str,
    run_id: String,
    result: RunResult,
    ending: Ending,
) {
    let error = result.error.clone();
    // A failure is logged by the database. The next session then finds no process and ends the run.
    let _ = shared
        .database
        .call(move |connection| store::finish_run(connection, &run_id, &result, &ending))
        .await;
    shared.end(session_id, error);
}

fn failed(error: RunError) -> RunResult {
    RunResult {
        outcome: RunOutcome::Failed,
        error: Some(error),
        text: None,
        cost_usd: None,
    }
}

fn stopped(cost_usd: Option<f64>) -> RunResult {
    RunResult {
        outcome: RunOutcome::Stopped,
        error: None,
        text: None,
        cost_usd,
    }
}

async fn stop_requested(stop: &mut watch::Receiver<StopRequest>) {
    // Cannot fail, because the registry keeps the sender.
    let _ = stop.wait_for(|request| *request > StopRequest::None).await;
}

/// Everything that has to be true before the agent is started. Can be interrupted at any time.
async fn prepare(
    shared: &Arc<Shared>,
    spec: &RunSpec,
    run_id: &str,
) -> Result<(Program, RunCommand), RunError> {
    let runtime = &shared.runtime;
    let spawn_error = |message| RunError::new(RunErrorCode::SpawnError, message);
    let environment = shared.host.environment().await;
    let path = probe::find(&**runtime, environment).ok_or_else(|| {
        RunError::new(
            RunErrorCode::NotInstalled,
            format!(
                "{} is not installed, or its program \u{201c}{}\u{201d} is not in the PATH of your login shell.",
                runtime.name(),
                runtime.program()
            ),
        )
    })?;
    if !spec.directory.is_dir() {
        return Err(spawn_error(format!(
            "The directory {} does not exist.",
            spec.directory.display()
        )));
    }
    let bridge = shared.bridge(run_id).await.map_err(|problem| {
        spawn_error(format!(
            "The agent could not ask for permission, because the connection to AgentDesk cannot be opened: {problem}."
        ))
    })?;
    let command = runtime.build_run(&spec.request, &bridge);
    let variables = environment.variables.iter();
    let program = Program {
        path,
        arguments: command.arguments.clone(),
        directory: spec.directory.clone(),
        environment: variables
            .filter(|(name, _)| !command.without.iter().any(|without| *name == without))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect(),
    };
    Ok((program, command))
}

/// What the agent said about the run itself.
#[derive(Default)]
struct Report {
    problem: Option<RunErrorCode>,
    finished: Option<Finished>,
}

async fn execute(
    shared: &Shared,
    session_id: &str,
    run_id: &str,
    program: Program,
    command: RunCommand,
    stop: &mut watch::Receiver<StopRequest>,
) -> (RunResult, Ending) {
    let containment = shared.host.containment().await;
    let launched = launch(containment, run_id, &program, Stdio::piped()).await;
    let (mut main, group) = match launched {
        Ok(started) => started,
        Err(problem) => {
            let error = RunError::new(RunErrorCode::SpawnError, problem);
            return (failed(error), Ending::default());
        }
    };
    if let Some(mut input) = main.input.take() {
        // On its own, because a long prompt does not fit into the pipe at once. Closes it at the end.
        tokio::spawn(async move { input.write_all(command.input.as_bytes()).await });
    }
    let (sender, mut lines) = mpsc::unbounded_channel();
    if let Some(output) = main.child.stdout.take() {
        tokio::spawn(read_lines(output, sender));
    }
    let errors = main
        .child
        .stderr
        .take()
        .map(|output| tokio::spawn(read_end(output)));

    let mut report = Report::default();
    let is_stopped = loop {
        tokio::select! {
            biased;
            () = stop_requested(stop) => break true,
            Some(line) = lines.recv() => report.read(shared, session_id, &line).await,
            _ = main.wait() => break false,
        }
    };

    let mut forced = false;
    let is_forced = || *stop.borrow() == StopRequest::Force;
    if is_stopped {
        shared.begin_stop(session_id);
        forced = stop_group(&group, Some(&mut main), &STOP_STEPS, is_forced).await;
    } else if !is_empty(&group).await {
        shared.begin_stop(session_id);
        forced = stop_group(&group, Some(&mut main), &CLEAN_UP, is_forced).await;
    }
    let rest = async {
        while let Some(line) = lines.recv().await {
            report.read(shared, session_id, &line).await;
        }
    };
    let _ = timeout(OUTPUT_TIMEOUT, rest).await;
    let errors = match errors {
        Some(errors) => timeout(OUTPUT_TIMEOUT, errors).await,
        None => Ok(Ok(String::new())),
    };
    let errors = errors.ok().and_then(Result::ok).unwrap_or_default();

    let result = judge(
        shared.runtime.name(),
        report,
        main.status,
        is_stopped,
        &errors,
    );
    let ending = Ending {
        exit_code: main.status.and_then(|status| status.code()),
        exit_signal: main.status.and_then(|status| status.signal()),
        failure_reason: result.error.as_ref().map(|error| error.code.as_str()),
        forced,
    };
    (result, ending)
}

impl Report {
    async fn read(&mut self, shared: &Shared, session_id: &str, line: &str) {
        for event in shared.runtime.parse_line(line) {
            match event {
                AgentEvent::Started(info) => {
                    let id = session_id.to_owned();
                    // A failure is logged by the database. Continuing would then fail later.
                    let _ = shared
                        .database
                        .call(move |connection| store::set_conversation_started(connection, &id))
                        .await;
                    shared.report(session_id, |status| {
                        status.runtime = Some(info);
                        status.last_activity_at = Some(now_ms());
                    });
                }
                AgentEvent::Activity(step) => {
                    let activity = shared.report(session_id, |status| {
                        status.last_activity_at = Some(now_ms());
                    });
                    activity.add(step);
                }
                AgentEvent::Problem(code) => self.problem = Some(code),
                AgentEvent::Finished(finished) => self.finished = Some(finished),
            }
        }
    }
}

/// Decides what became of a run. Both the agent's own report and its exit code have to be good.
fn judge(
    name: &str,
    report: Report,
    exit: Option<ExitStatus>,
    is_stopped: bool,
    errors: &str,
) -> RunResult {
    let succeeded = exit.is_some_and(|status| status.success());
    let cost_usd = report
        .finished
        .as_ref()
        .and_then(|finished| finished.cost_usd);
    let text = report
        .finished
        .as_ref()
        .and_then(|finished| finished.text.clone());
    let reported = report.finished.map(|finished| finished.error);
    let error = match reported {
        Some(None) if succeeded || is_stopped => {
            return RunResult {
                outcome: RunOutcome::Completed,
                error: None,
                text,
                cost_usd,
            };
        }
        _ if is_stopped => return stopped(cost_usd),
        Some(Some(_)) if report.problem == Some(RunErrorCode::SignInRequired) => RunError::new(
            RunErrorCode::SignInRequired,
            format!("{name} is not signed in, or its sign-in is no longer valid."),
        ),
        Some(Some(error)) => error,
        _ => RunError::new(RunErrorCode::Exited, exit_message(name, exit, errors)),
    };
    RunResult {
        text,
        cost_usd,
        ..failed(error)
    }
}

fn exit_message(name: &str, exit: Option<ExitStatus>, errors: &str) -> String {
    let code = exit.and_then(|status| status.code());
    let mut message = match exit.and_then(|status| status.signal()) {
        Some(signal) => format!("{name} was ended by another program (signal {signal})."),
        None => format!(
            "{name} ended without a result (exit code {}).",
            code.unwrap_or_default()
        ),
    };
    let errors = reveal(errors.trim());
    if !errors.is_empty() {
        message += &format!("\n{errors}");
    }
    message
}

/// Passes complete lines on. Never waits for the receiver, because an agent that cannot write does
/// not end.
async fn read_lines(output: ChildStdout, lines: mpsc::UnboundedSender<String>) {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    let mut is_too_long = false;
    loop {
        let (used, is_complete) = match output.fill_buf().await {
            Ok([]) | Err(_) => break,
            Ok(buffer) => match buffer.iter().position(|byte| *byte == b'\n') {
                Some(end) => {
                    line.extend_from_slice(&buffer[..end]);
                    (end + 1, true)
                }
                None => {
                    line.extend_from_slice(buffer);
                    (buffer.len(), false)
                }
            },
        };
        output.consume(used);
        if line.len() > MAX_LINE_BYTES {
            is_too_long = true;
            line.clear();
        }
        if is_complete {
            if is_too_long {
                tracing::warn!("a message of an agent was too long");
            } else {
                let _ = lines.send(String::from_utf8_lossy(&line).into_owned());
            }
            is_too_long = false;
            line.clear();
        }
    }
    if !line.is_empty() && !is_too_long {
        let _ = lines.send(String::from_utf8_lossy(&line).into_owned());
    }
}

/// Reads everything and returns the end of it.
async fn read_end(mut output: ChildStderr) -> String {
    let mut end = Vec::new();
    let mut chunk = [0; 4096];
    while let Ok(length @ 1..) = output.read(&mut chunk).await {
        end.extend_from_slice(&chunk[..length]);
        let excess = end.len().saturating_sub(MAX_ERROR_BYTES);
        end.drain(..excess);
    }
    String::from_utf8_lossy(&end).into_owned()
}

/// Owns processes that were found running at startup.
pub(super) async fn watch_left_over(
    shared: Arc<Shared>,
    run: OpenRun,
    group: Group,
    mut stop: watch::Receiver<StopRequest>,
) {
    let gone = async {
        while !is_empty(&group).await {
            sleep(LEFT_OVER_INTERVAL).await;
        }
    };
    let is_stopped = tokio::select! {
        () = gone => false,
        () = stop_requested(&mut stop) => true,
    };
    let mut ending = Ending::default();
    if is_stopped {
        shared.begin_stop(&run.session_id);
        let is_forced = || *stop.borrow() == StopRequest::Force;
        ending.forced = stop_group(&group, None, &CLEAN_UP, is_forced).await;
    }
    finish(&shared, &run.session_id, run.id, RunResult::lost(), ending).await;
}
