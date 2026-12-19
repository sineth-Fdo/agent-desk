# Architecture

Linux is the only supported platform for the MVP. Platform-specific code is confined to `process/`, `infrastructure/files.rs` and the signal handling in `lib.rs`, so macOS and Windows can be added later.

## 1. System overview

```
┌────────────────────────── AgentDesk window (WebKitGTK) ─────────────────────────┐
│ React UI: features/* → typed client (services/) → invoke() / Channel / listen() │
└───────────────────────────────────────┬─────────────────────────────────────────┘
                                        │ Tauri IPC (allow-listed commands only)
┌───────────────────────────────────────▼─────────────────────────────────────────┐
│ Rust core                                                                       │
│  commands/        thin handlers: deserialize, call a use case, map errors       │
│  application/     use cases: projects, workspaces, services, agents, tasks      │
│  domain/          types, state machines, validation, graph checks (no I/O)      │
│  process/         supervisor, scopes, environment, log pipeline, ports          │
│  agents/          AgentRuntime trait, Claude Code runtime, event normalizer     │
│  infrastructure/  SQLite, project files, git, external IDE                      │
└──────────┬───────────────────────┬──────────────────────────┬───────────────────┘
           │                       │                          │
     SQLite + log files      dev services              claude -p processes
     (app data directory)    (one scope each)          (one scope per run)
```

Dependencies point inward: `commands → application → domain`. A trait is introduced only where a test double or a second implementation is needed, which so far is only planned for `AgentRuntime`. The supervisor is tested with real processes, and the repositories with real SQLite databases.

## 2. Technology decisions

| Decision | Choice | Reason |
| - | - | - |
| SQLite access | `rusqlite` (bundled) with `rusqlite_migration`, not SQLx | One local user and one file. SQLx's async pool and compile-time query database add build complexity without a benefit here. Calls run in `spawn_blocking`. |
| Shared types | `ts-rs` generates TypeScript from Rust types | `tauri-specta` for Tauri 2 is still a release candidate. `npm run check:bindings` fails if the generated files are stale. |
| Backend data in React | TanStack Query | Caching and invalidation for command results. Addition to the original stack. |
| Live state in React | The same TanStack Query cache | Service states pushed from Rust are merged into the cached list by version. This list is loaded once and never dropped. The separate Zustand store that was planned is not needed. |
| Log viewer | Own component with a small ANSI color parser, not xterm.js | xterm.js adds `<style>` elements at runtime, which the content security policy blocks. Logs need colors and scrolling, not a terminal. |
| Package manager | npm | Ships with Node. A project `.npmrc` pins the public registry. |
| Process containment | systemd user scopes | Process groups alone leak detached children. See section 4. |
| Git | The `git` executable, called with argument arrays | Matches the user's configuration, hooks and credentials. `git2` would add a second implementation of Git behavior. |

## 3. Frontend/backend communication

Three mechanisms, each with one purpose:

| Mechanism | Used for | Examples |
| - | - | - |
| Commands (`invoke`) | Request/response, all mutations | `project_add`, `service_start`, `agent_send_prompt` |
| Channels | Ordered, high-volume streams | `log_follow(serviceId)`, `agent_stream(sessionId)` |
| Events (`listen`) | Small, low-rate broadcasts | `service://status`, `app://closing`, later `session://state`, `approval://requested` |

Tauri's documentation states that its event system is not designed for low latency or high throughput, which is why logs and agent output use channels.

Rules:

- A command must be registered, listed in `build.rs` and allowed in `capabilities/main.json`. Otherwise Tauri rejects the call before the handler runs.
- Every command returns `Result<T, AppError>`, where `AppError` is `{ code, message, details? }`. `code` is a closed enum the UI can switch on, such as `PATH_NOT_FOUND`, `PORT_IN_USE`, `INVALID_TRANSITION` or `CLI_NOT_FOUND`.
- The frontend sends IDs, not paths or command lines. Paths and commands enter through a few validated commands (`project_add`, `service_create`, `service_update`).
- A state event carries the full new state and a version number. A view that mounts late calls the matching `*_list` command, then applies events with a higher version.
- The webview may listen to events, but not send them.
- The screen that makes a change refetches. Rust changes only states by itself so far, and those have their own event. A `data://changed { entity, id }` event is added when Rust also changes stored data by itself, at the earliest in Phase 5.
- What AgentDesk can read from a project directory (whether it exists, its Git root, its technologies) is never stored. `project_list` reads it each time, and the UI asks again when the window gets focus.

### Command surface by phase

| Phase | Commands |
| - | - |
| 1 | `app_info`, `settings_get`, `settings_set` |
| 2 | `project_pick_directory`, `project_add`, `project_list`, `project_rename`, `project_remove` |
| 3 | `workspace_list`, `workspace_create`, `workspace_update`, `workspace_delete` |
| 4 | `service_list`, `service_get`, `service_create`, `service_update`, `service_delete`, `service_status_list`, `service_start`, `service_stop`, `service_restart`, `workspace_start`, `workspace_stop`, `profile_list`, `profile_create`, `profile_update`, `profile_delete`, `log_follow`, `log_unfollow`, `log_search`, `runner_status`, `app_force_close` |
| 5 | `claude_status`, `claude_open_login`, `agent_save`, `session_create`, `agent_send_prompt`, `session_stop`, `session_list`, `agent_stream`, `approval_list`, `approval_decide` |
| 6 | `events_query` |
| 7 | `git_status`, `git_diff`, `git_log`, `project_open_in_ide` |
| 8 | `task_save`, `task_list`, `task_set_status`, `task_set_dependencies` |

## 4. Process management

### 4.1 Containment

Each managed process starts in its own systemd user scope and its own process group:

```
systemd-run --user --scope --collect --quiet --unit=agentdesk-<processRunId> -- <command> <args…>
```

The scope also gets a fixed description, because systemd would otherwise write the whole command line to the system log.

With `--scope`, `systemd-run` replaces itself with the target command. The PID AgentDesk spawned is therefore the service's PID, and stdout, stderr and the environment are inherited normally.

This was tested on the development machine with a process that starts one ordinary child and one child that calls `setsid`, as build daemons do:

| Method | Ordinary child | Detached child |
| - | - | - |
| `SIGTERM` to the process group | Killed | **Survived** |
| Writing to the scope's `cgroup.kill` | Killed | Killed |

Starting a trivial command in a scope took about 25 ms.

At startup, AgentDesk runs `cat /proc/self/cgroup` in a scope. This shows whether scopes work and in which cgroup directory systemd creates them. `cgroup.kill` needs Linux 5.14.

A start counts as done only when the process is inside its scope. If it were stopped before that, systemd would keep the empty scope.

**Fallback.** Every process also gets an `AGENTDESK_RUN_ID` environment variable, which its children inherit. Where scopes are not available, AgentDesk finds the processes of a run through `/proc` by this variable. A process that clears its environment is missed, so Settings shows that containment is reduced.

### 4.2 Supervisor

One Tokio task owns each run of a service. It is the only code that can change the state, so transitions cannot race. Other code sends it stop requests and reads the state from a `watch` channel.

```
STOPPED ──start──▶ STARTING ──ready──▶ RUNNING ──stop──▶ STOPPING ──exited──▶ STOPPED
                      │                   │
                      └──error/timeout────┴──unexpected exit──▶ FAILED ──start──▶ STARTING
                         (by way of STOPPING if processes are left)

UNKNOWN: set only at startup, when a previous run's scope still exists
         ──stop──▶ STOPPING      ──scope gone──▶ STOPPED
```

Starting a service that is starting or running, and stopping one that is stopped, do nothing. A start is rejected with `INVALID_TRANSITION` while the service is stopping, while it is `UNKNOWN`, and while AgentDesk is closing. `FAILED` always has a reason and a message: `spawn_error`, `port_in_use`, `startup_timeout`, `exited`, `signaled` or `dependency_failed`. Stopping a service in `STARTING` is allowed and moves it to `STOPPING`.

When the process that AgentDesk started ends by itself:

| Exit | Processes left | Result |
| - | - | - |
| Code other than 0, or a signal | Any | `FAILED`. What is left is stopped. |
| Code 0 | Some | Still running. Some commands put their work into the background. |
| Code 0 | None | `FAILED`, because a service should not end by itself |

**Ready** means:

- With an expected port: a process *that belongs to this run* is listening on it. A container's port is opened by Docker and does not count, so the port has to be left empty. The message after the time limit says so.
- Without one: the process is still alive after 2 s.

If the startup timeout (default 60 s, configurable per service) passes first, the service is stopped and marked `FAILED`.

### 4.3 Stop sequence

1. Send `SIGTERM` to every process in the scope.
2. Wait for the scope to become empty (default 10 s, configurable per service).
3. Write to `cgroup.kill`. The UI reports that the stop was forced.

A service counts as stopped when its scope is empty, not when the first PID exits.

Step 1 reaches detached processes too. With a signal to the process group only, they would always be killed after the full waiting time. Each process is signalled through a pidfd, and its membership is checked after the pidfd is opened, so a reused PID cannot be hit.

### 4.4 Ports

Before a start, AgentDesk looks for a listener on the expected port in `/proc/net/tcp` and `/proc/net/tcp6`. If it finds one, the service becomes `FAILED(port_in_use)`, and the message names the owning process where that is readable. AgentDesk never kills a process because of the port it uses.

Some dev servers pick another port when theirs is busy. The UI shows the ports that the service really uses. A service with an expected port fails if it only opens a different one, and the message names that port.

### 4.5 Workspace start

Dependencies form a graph that is checked for cycles when saved. They can cross projects. Starting a service also starts what it depends on. Independent services start in parallel, and each one waits until its dependencies are `RUNNING`. If a dependency fails, its dependents become `FAILED(dependency_failed)` and unrelated services continue.

The user chooses a profile or all services of the workspace's projects. The workspace's default profile, if it has one, is preselected. Stopping a workspace stops all services of its projects, dependents first. Dependencies in projects outside the workspace keep running, because something else may use them.

A service that is running cannot be deleted, and its project cannot be removed.

### 4.6 Environment

Applications launched from the desktop do not inherit `PATH` changes made in shell startup files. On the development machine, the desktop session finds `claude`, `git` and `code`, but **not `node`, `npm` or `bun`**, because nvm and bun are configured only in `.bashrc`.

At startup AgentDesk runs the user's login shell once (`$SHELL -ilc`), reads its environment, and uses it for services. The call has a 10 s timeout and falls back to the inherited environment with a warning in Settings. Changes to the startup files count after AgentDesk is restarted. Captured values are kept in memory and are never logged or sent to the UI.

The variables of the service's env file are applied on top, then the ones from its form. This also covers per-service toolchains, for example a different `JAVA_HOME`.

Env files are read by AgentDesk's own small parser (`domain/env_file.rs`). Tools disagree about details of this format, so it follows what most of them accept, and changes values as little as possible:

| In the file | Result |
| - | - |
| Unquoted text, such as `My App`, `it's` or `{"k": 1}` | Kept. A `#` begins a comment only after a space. |
| `${NAME}` | Replaced by an earlier variable of the file or one of the login environment, except between `'` or `` ` ``. |
| `$` in any other place, such as in `pa$word` | Kept |
| `\n`, `\"` and similar | Replaced only between `"` |

### 4.7 Logs

```
stdout/stderr → reader tasks → ring buffer (per service) → batcher (50 ms / 64 KB) → Channel → UI
                                     └→ rotating log file
```

- The reader never waits for the UI. A slow view loses old lines and shows how many were skipped, and the service never blocks on a full pipe.
- The ring buffer holds up to 5,000 lines or 4 MB. Both outputs are merged in the order in which they arrive.
- Lines longer than 16 KB are split. Invalid UTF-8 is replaced. Of a line that is overwritten with `\r`, such as a progress bar, only the last text is kept.
- Logs are stored in files, not SQLite: `logs/services/<service id>/<run id>.log`, at most two parts of 20 MB per run. The latest 5 runs per service are kept. Deleting a service deletes them.
- The viewer shows the latest run, also after a restart of AgentDesk. The search reads the log file of that run and shows the last 500 matches.
- The log viewer is read-only. An interactive terminal needs a PTY and is a separate feature, outside the MVP.

### 4.8 Startup and shutdown

**Startup:** open the database, run migrations and show the window. Finding scopes, reconciling old processes and loading the environment happen in the background. Commands that depend on them wait.

Reconciliation handles every `process_runs` row that has no end time:

- The boot ID differs: the machine restarted. Mark it ended.
- Same boot, scope gone: mark it ended with an unknown exit code.
- Same boot, scope still has processes (AgentDesk crashed): show it as `UNKNOWN` and offer **Stop**. AgentDesk cannot reattach to its output.

Scope names are unique per run, so a reused PID can never be mistaken for a managed process.

**Shutdown** begins when the window is closed, or on `SIGTERM`, `SIGINT` or `SIGHUP`: refuse new starts, stop everything in parallel using the sequence above, including what an earlier session left, write the final states, exit. This also applies when no service is active, because a start can be on its way. The window shows what is still running and a **Kill them now** button. A second signal has the same effect.

Only "Stop managed processes on exit" is offered at first. Leaving processes running is deferred: once AgentDesk exits, the pipes it reads close, and a service that writes to stdout can fail. Supporting it safely requires services to log directly to files (Phase 10).

## 5. Claude Code integration

Everything here comes from the official documentation as of December 2026 and from `claude` 2.1.351 on the development machine. Sources are listed at the end. No agent run has been made yet: Phase 5 starts with a test of these assumptions.

### 5.1 Model: one process per turn

- A **session** is a conversation identified by a UUID that AgentDesk generates.
- A **run** is one `claude -p` process that handles one prompt and exits.

```
claude -p --output-format stream-json --verbose
       --session-id <uuid>            # first run
       --resume <uuid>                # later runs
       --permission-mode <default|acceptEdits|plan>
       --setting-sources <user | user,project,local>
       --settings <generated file containing the approval hook>
```

The working directory is the project path. The prompt goes to stdin, so it does not appear in process listings.

**Why not one long-lived process per session?** The CLI does accept streaming input, but the documented way to interrupt or reconfigure such a session is the Agent SDK. The wire protocol behind that is not documented for direct CLI use. One process per turn uses only documented flags, gives an unambiguous end (process exit), uses no memory between turns, and makes resuming after a reboot the same operation as sending the next prompt. The cost is CLI startup time on each turn.

Flags such as `--settings` are not restored on resume, and `-p --resume` does not restore most permission modes, so every run passes all flags again.

### 5.2 Session states

| State | Meaning |
| - | - |
| `IDLE` | No process. Ready for a prompt. |
| `RUNNING` | A run is active. |
| `AWAITING_APPROVAL` | A run is blocked on a permission decision. |
| `STOPPING` | A stop was requested. |
| `FAILED` | The last run failed. A new prompt can still be sent. |
| `UNKNOWN` | A scope survived an AgentDesk crash. |

**Stopping a run:** `SIGINT` (ends the turn), then `SIGTERM` (Claude Code terminates its running Bash command and exits with code 143), then `cgroup.kill`.

**Detecting failure:** check the exit code *and* `is_error` in the `result` message. When an API error ends a run, `subtype` is still `"success"`.

### 5.3 Approvals

In `-p` mode nobody can answer a permission prompt, so a tool call that needs approval is denied unless something approves it. AgentDesk supplies a `PermissionRequest` hook through `--settings`:

```
claude ──stdin JSON──▶ agentdesk --hook-bridge ──Unix socket──▶ AgentDesk ──▶ approval dialog
       ◀─ allow/deny ─                         ◀───────────────           ◀── user's decision
```

- The bridge can only submit a request and wait. Decisions are made only in the UI, so an agent that reaches the socket cannot approve itself.
- It fails closed: if AgentDesk is gone, the hook times out, or hooks are disabled, Claude Code denies the call.
- Two tools, `AskUserQuestion` and `ExitPlanMode`, need a full permission host and are unavailable with this approach. If they are needed, the documented alternative is an MCP tool passed with `--permission-prompt-tool`.

### 5.4 Event normalization

| AgentDesk event | Source | Reliability |
| - | - | - |
| `agent_started` | `system/init` message | Reliable |
| `agent_completed`, `agent_failed` | `result` message and exit code | Reliable |
| `agent_waiting` | Run ended, or approval pending | Derived by AgentDesk |
| `tool_started`, `tool_completed` | `tool_use` and `tool_result` blocks | Reliable |
| `file_read` | `Read` tool with a successful result | Reliable for that tool |
| `file_modified` | `Edit`, `Write`, `NotebookEdit` with a successful result | **Partial.** Changes made by shell commands are not reported. |
| `approval_required` | `PermissionRequest` hook | Reliable, except network requests from sandboxed commands |
| `task_started`, `task_completed` | AgentDesk's own task records | Reliable |
| `api_retry` | `system/api_retry` message | Reliable |

Because `file_modified` is partial, the UI labels it "edited by tool" and links to Git Changes, which is the authoritative list. When two agents share a working tree, Git cannot show which one made a change. Worktrees (Phase 9) solve this.

Messages with a `parent_tool_use_id` belong to a subagent and are displayed under that tool call. Unknown message types are counted and ignored, because the format can gain types at any release.

AgentDesk never parses the transcript files in `~/.claude/projects`. Their format is documented as internal and subject to change.

### 5.5 Authentication and billing

- **Check:** `claude auth status` exits with 0 when signed in and 1 when not. AgentDesk reads `loggedIn` and `authMethod` from its JSON. The output also includes the account's email and organization, which are discarded and never logged.
- **Sign in:** AgentDesk opens the user's terminal running `claude auth login`, then checks again. The sign-in happens entirely in Anthropic's own flow.
- **Billing:** with a plan sign-in, `claude -p` draws from the same subscription limits as interactive use. Parallel agents use up those limits proportionally faster. If `ANTHROPIC_API_KEY` is set, usage may be billed to that key instead, so the UI always shows the active `authMethod`.

### 5.6 Constraints to watch

| Constraint | Effect | Response |
| - | - | - |
| `--bare` is documented to become the default for `-p` | Bare mode ignores subscription sign-ins and skips hooks. Agents would stop authenticating, and calls needing approval would be denied. | Show a warning for CLI versions newer than the last tested one. Re-check at each upgrade. |
| `-p` skips the workspace trust dialog | A repository's own hooks and `.mcp.json` servers run without asking | AgentDesk has its own trust step. See [SECURITY.md](SECURITY.md). |
| Transcripts are deleted after 30 days by default | Old sessions appear in history but cannot be resumed | Show "transcript no longer available" and offer a new session. |
| Anthropic's terms restrict third-party products | No embedded Claude.ai login and no Claude branding in the product name or logo. Offering AgentDesk to others may require the Commercial Terms. | Use the unmodified, user-installed CLI. Review the terms before distributing. |

### 5.7 Provider abstraction

```rust
trait AgentRuntime {
    async fn probe(&self) -> RuntimeStatus;                         // installed, version, auth
    fn build_run(&self, req: &RunRequest) -> Result<ProcessSpec>;   // the supervisor spawns it
    fn parse_line(&self, line: &str) -> Vec<AgentEvent>;            // normalized events
}
```

Runtimes describe processes but do not spawn them, so every provider gets the same containment, logging and shutdown. The test runtime is a script that replays recorded output, so automated tests need no Claude account.

## 6. Frontend

- `features/<name>/` holds screens, components and hooks for one module. Shared primitives live in `components/`.
- Only `services/` imports `@tauri-apps/api`. Tests replace that one layer.
- Monaco and its workers are bundled. The `@monaco-editor/react` default loads Monaco from a CDN, which the content security policy blocks.
- The log viewer appends lines in blocks, so a new batch does not render the old ones again. It keeps following the output until the user scrolls up.
- React Flow shows agents, tasks, projects and dependencies. It does not show agent-to-agent communication, because the runtime does not expose any.

## 7. Sources

- Claude Code: [headless](https://code.claude.com/docs/en/headless), [CLI reference](https://code.claude.com/docs/en/cli-reference), [hooks](https://code.claude.com/docs/en/hooks), [sessions](https://code.claude.com/docs/en/sessions), [permissions](https://code.claude.com/docs/en/permissions), [legal and compliance](https://code.claude.com/docs/en/legal-and-compliance)
- Billing: [Agent SDK with your Claude plan](https://support.claude.com/en/articles/15036540)
- Tauri: [prerequisites](https://v2.tauri.app/start/prerequisites/), [calling the frontend](https://v2.tauri.app/develop/calling-frontend/), [AppImage limitations](https://v2.tauri.app/distribute/appimage/)
