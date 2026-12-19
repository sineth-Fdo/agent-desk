//! The other end of `approvals`. An agent runs `agentdesk --hook-bridge <socket> <run>` when a tool
//! call needs permission. It passes the request on, waits for the user's decision and prints it.
//!
//! Whatever goes wrong, it prints nothing and reports a failure. The agent then denies the call.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

use serde_json::{Value, json};

pub const ARGUMENT: &str = "--hook-bridge";
pub(super) const MAX_REQUEST_BYTES: u64 = 32 * 1024 * 1024;

pub fn run(mut arguments: impl Iterator<Item = OsString>) -> ExitCode {
    let (Some(socket), Some(run_id)) = (arguments.next(), arguments.next()) else {
        eprintln!("This option is used by AgentDesk itself.");
        return ExitCode::FAILURE;
    };
    let Ok(run_id) = run_id.into_string() else {
        return ExitCode::FAILURE;
    };
    let answer = UnixStream::connect(socket)
        .and_then(|stream| ask(stream, &run_id, io::stdin().lock()))
        .and_then(|answer| io::stdout().write_all(answer.as_bytes()));
    match answer {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("AgentDesk could not ask the user: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The request is one line. The answer is everything that comes back.
fn ask(mut stream: UnixStream, run_id: &str, input: impl Read) -> io::Result<String> {
    let request: Value = serde_json::from_reader(input.take(MAX_REQUEST_BYTES))?;
    let mut message = json!({ "runId": run_id, "request": request }).to_string();
    message.push('\n');
    stream.write_all(message.as_bytes())?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    if answer.is_empty() {
        return Err(io::Error::other("there was no decision"));
    }
    Ok(answer)
}
