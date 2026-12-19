//! Receives permission requests from the `bridge` and waits for the user's decision.
//!
//! A connection can only ask and wait. Decisions come from `Sessions::decide`, which only the UI
//! calls, so an agent that finds the socket cannot approve its own requests.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Weak};

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use uuid::Uuid;

use super::bridge::MAX_REQUEST_BYTES;
use super::sessions::Shared;
use crate::domain::session::{Approval, Decision};
use crate::infrastructure::database::sessions as store;
use crate::infrastructure::files::create_private_dir;
use crate::process::managed::blocking;

pub(super) const SOCKET: &str = "approvals.sock";

/// Starts to listen. There is only one AgentDesk, so an existing socket is a leftover.
pub(super) fn open(directory: &Path, shared: &Arc<Shared>) -> io::Result<()> {
    create_private_dir(directory)?;
    let path = directory.join(SOCKET);
    match fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let listener = UnixListener::bind(&path)?;
    // The directory keeps other users out already.
    fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    let shared = Arc::downgrade(shared);
    tauri::async_runtime::spawn(async move { accept(listener, shared).await });
    Ok(())
}

async fn accept(listener: UnixListener, shared: Weak<Shared>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                tauri::async_runtime::spawn(async move {
                    if let Err(problem) = serve(stream, &shared).await {
                        tracing::warn!(problem, "a permission request was refused");
                    }
                });
            }
            Err(error) => {
                tracing::error!(%error, "could not accept a permission request");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    }
}

/// Closing the connection without an answer makes the bridge fail, and the agent denies the call.
async fn serve(stream: UnixStream, shared: &Arc<Shared>) -> Result<(), &'static str> {
    let peer = stream.peer_cred().map_err(|_| "the sender is not known")?;
    if peer.uid() != rustix::process::getuid().as_raw() {
        return Err("the sender is another user");
    }
    let (input, mut output) = stream.into_split();
    let mut input = BufReader::new(input.take(MAX_REQUEST_BYTES));
    let mut line = Vec::new();
    let read = input.read_until(b'\n', &mut line).await;
    if read.is_err() || line.last() != Some(&b'\n') {
        return Err("the request is not complete");
    }
    let message: Value = serde_json::from_slice(&line).map_err(|_| "the request is not valid")?;
    drop(line);
    let run_id = message["runId"].as_str().ok_or("the run is missing")?;

    // Otherwise one agent could ask in the name of another.
    let group = shared.host.containment().await.group(run_id);
    let pid = peer.pid().ok_or("the sender is not known")?;
    if blocking(move || group.contains(pid)).await != Some(true) {
        return Err("the sender does not belong to the run");
    }

    let call = shared
        .runtime
        .parse_approval(&message["request"])
        .ok_or("the request is not understood")?;
    let approval = Approval {
        id: Uuid::now_v7().to_string(),
        tool: call.tool,
        summary: call.summary,
        detail: call.detail,
        truncated: call.truncated,
    };
    let id = approval.id.clone();
    let (stored, run) = (approval.clone(), run_id.to_owned());
    shared
        .database
        .call(move |connection| {
            store::add_approval(connection, &stored.id, &run, &stored.tool, &stored.summary)
        })
        .await
        .map_err(|_| "it could not be recorded")?;

    let decision = match shared.ask(run_id, approval) {
        None => None,
        Some(decision) => {
            let mut byte = [0];
            tokio::select! {
                decision = decision => decision.ok(),
                // The bridge sends nothing more, so this is the end of the connection.
                _ = input.read(&mut byte) => None,
            }
        }
    };
    shared.withdraw(&id);
    let recorded = match decision {
        Some(Decision::Allow) => "allowed",
        Some(Decision::Deny) => "denied",
        None => "expired",
    };
    let written = shared
        .database
        .call(move |connection| store::decide_approval(connection, &id, recorded))
        .await;
    if let Some(decision) = decision {
        // Nothing is allowed without a record of it.
        written.map_err(|_| "the decision could not be recorded")?;
        let answer = shared.runtime.answer(decision);
        let _ = output.write_all(answer.as_bytes()).await;
        let _ = output.shutdown().await;
    }
    Ok(())
}
