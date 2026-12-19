# Implementation Plan

## Environment report (19 December 2026)

| Item | Found | Status |
| - | - | - |
| OS | Ubuntu 26.04.1, GNOME on Wayland, x86_64, 12 threads, 14 GB RAM | OK |
| cgroup v2 and systemd user session | systemd 259; scopes tested | OK |
| Node.js / npm / bun | 24.18.0 / 11.16.0 / 1.4.5 | OK |
| Git | 2.53.0 | OK |
| Claude Code | 2.1.351, signed in with a claude.ai account | OK |
| C compiler, make, pkg-config | gcc 15.2, make 4.4.1, pkgconf 2.5.1 | OK |
| **Rust and Cargo** | Not installed | **Blocks Phase 1** |
| **Tauri system libraries** | `libwebkit2gtk-4.1-dev`, `build-essential`, `libxdo-dev`, `libssl-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev` not installed; all available from apt | **Blocks Phase 1** |
| **npm registry** | User-level `.npmrc` points every install to a private AWS CodeArtifact registry whose token has expired | Solved per project, see below |
| Xvfb | Not installed | Optional, for headless UI tests |

Installation commands are in the [README](../README.md#prerequisites-ubuntu--debian).

**Rust version.** Ubuntu packages Rust 1.93.1, which satisfies the crates below. rustup is still recommended: it provides the current stable version (1.100.1) and lets the repository pin a toolchain.

**npm registry.** AgentDesk will contain an `.npmrc` with `registry=https://registry.npmjs.org/`. This was tested with npm and bun: both resolve public packages, and the user-level file is unchanged. It also keeps private registry URLs out of the lockfile.

### Findings from existing projects

- FUSED Backend is a Bun/Node project (`bun run dev`), not Gradle as in the original example.
- Both frontends start with `next dev --experimental-https`, so health checks must use the port, not plain HTTP.
- `fused-backend` has nested packages (`aws/`, `models/`), so services need a working subdirectory.
- The default Java is version 8. A JVM service that needs a newer one must set its own `JAVA_HOME`.

## Versions

Checked against crates.io and the npm registry on 19 December 2026. Exact versions are fixed by the lockfiles.

| Rust | | Frontend | |
| - | - | - | - |
| tauri | 2.13 | react | 19.3 |
| tokio | 1.54 | vite | 8.4 |
| **rusqlite** | **0.43** | **typescript** | **6.0** |
| rusqlite_migration | 2.9 | tailwindcss | 4.3 |
| notify | 9.0 | @xyflow/react | 13.1 |
| ts-rs | 12.0 | monaco-editor | 0.58 |
| tracing | 0.1 | @tanstack/react-query | 5.108 |
| thiserror | 2.0 | react-router | 8.5 |
| rustix | 1 | vitest | 5.1 |
| shell-words | 1 | | |

Two packages are deliberately not the latest:

- **rusqlite 0.43**, not 0.44: `rusqlite_migration` 2.9 requires 0.43.
- **TypeScript 6.0**, not 7.1: `typescript-eslint` 8.76 supports versions below 6.1.

Tauri 3 is in alpha and is not used.

## Changes to the original specification

| Change | Reason |
| - | - |
| Approval dialog moves from Phase 9 to Phase 5 | In `-p` mode, every tool call that needs approval is denied if nothing can answer. Without the dialog, agents could not run tests or builds. |
| Project trust step added to Phase 5 | `claude -p` runs a repository's hooks and MCP servers without asking. |
| "Leave processes running on exit" moves from the MVP to Phase 10 | It needs file-based output to be safe. The default, stopping on exit, is unaffected. |
| Raw agent messages are not stored | They contain source code, which the specification says must not be in the database. |
| `docs/DEVELOPMENT.md` is written in Phase 1 | There is nothing to build yet. |

## Phases

A phase is finished when its acceptance criteria have been demonstrated, `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, type checking, ESLint, Vitest and the production build all pass, and the documentation is updated.

### Phase 1: Foundation
Tauri and React scaffold, navigation, dark theme, error type, generated types, SQLite with the first migration, logging, single-instance lock, strict CSP and capabilities.
**Done when:** the window opens, the UI displays data returned by a Rust command, and migrations run on both a new and an existing database.

**Status:** complete, 19 December 2026. Left for later phases:

- `SIGTERM`, such as at logout, ends AgentDesk without its shutdown sequence. SQLite recovers by itself, but Phase 4 must handle the signal so that services are stopped.
- The end-to-end check of the real window was run by hand with a script. It becomes an automated WebdriverIO test in Phase 10.

### Phase 2: Projects
Directory picker, path validation, Git and technology detection, missing-directory state, archive and restore.
**Done when:** a project survives a restart, and a test proves that removing it leaves the directory unchanged.

**Status:** complete, 19 December 2026. Notes:

- Git state and technologies are read from disk instead of stored, so the `projects` table is smaller than first designed.
- A project whose directory was moved is shown as "Directory not found". To continue, remove it and add the new location, which creates a new project. Moving a registration to a new path can be added when projects have history worth keeping (Phase 5).
- Project commands are configured as services in Phase 4.
- Directories are checked one after another without a time limit. A project on a network drive that stops responding delays the whole list.

### Phase 3: Workspaces
Create, edit and delete workspaces and choose their projects.
**Done when:** a workspace with several repositories survives a restart.

**Status:** complete, 19 December 2026. Notes:

- A workspace is saved as a whole: name, description and projects in one transaction. The planned `workspace_get` and `workspace_set_projects` commands were not needed.
- Projects are listed by name everywhere, so `workspace_projects` has no `position` column. If workspaces need their own order, a later migration can add it.
- Workspace names must be unique, but `Shop` and `shop` count as different names.
- Profiles, and starting and stopping a workspace, are part of Phase 4.

### Phase 4: Services
The largest phase, built in this order:
1. State machine and supervisor, tested with fixture processes
2. Scopes, stop sequence, shutdown on window close and on `SIGTERM`, reconciliation after a crash
3. Login-shell environment
4. Log pipeline and viewer
5. Ports and readiness
6. Service forms, dependencies, profiles, workspace start and stop

**Done when:** a test frontend and backend can be started, observed and stopped individually and together, and an automated test confirms that no process survives, including one that detaches with `setsid`.

**Status:** complete, 19 December 2026. Both parts of the criterion are covered by automated tests with real processes in `src-tauri/tests/services/`, and were repeated by hand in the release build, including closing the window, `SIGTERM` and recovery after `SIGKILL`.

Changes to the design, explained in ARCHITECTURE:

- A stop signals every process of the scope, not only the process group.
- The log viewer is our own component, because xterm.js conflicts with the content security policy. Zustand was not needed either.
- `process_runs` has no PID or scope column, and covers services only until Phase 5 rebuilds it.
- The command names differ from the first design. The `data://changed` event is not needed yet.
- The automated end-to-end test moved to Phase 10. It needs the `webkit2gtk-driver` package, which the development machine's apt sources do not offer.

Measured in the release build with a service that prints 5,000 colored lines per second while its log is open: 5% of one CPU core for AgentDesk and 85% for the web view, which had to draw without a graphics card. The window stayed usable.

Known limitations:

- Many tools print colors only to a terminal, so their logs have none unless a variable such as `FORCE_COLOR=1` is set for the service.
- A line appears once it is complete. A prompt without a line break is not shown until the service ends.
- The output of a service that survived a crash of AgentDesk cannot be shown any more. The service can only be stopped.
- Without systemd scopes, a detached process that clears its environment is missed.
- Containers belong to Docker, not to the service that started them. `docker compose up` stops its containers when it is asked to end, but containers stay if it has to be killed or was started with `-d`.
- Stopping a workspace does not stop dependencies in projects outside it.
- If AgentDesk ends without a signal it can handle, for example because the display is gone, services keep running. The next start finds them and offers to stop them.
- Forms discard unsaved changes without asking.

### Phase 5: Claude Code
Starts with a short test against the real CLI that records sample output for fixtures and confirms: stream message shapes, `SIGINT` and `SIGTERM` behavior, resume, the approval hook, and `--setting-sources`. It uses a small amount of the signed-in account's usage limits, so it runs only with the user's agreement.
Then: detection, sign-in status, agents, sessions, runs, trust, approvals.
**Done when:** several sessions run in registered projects at once, one can be stopped without affecting the others, an approval can be granted and denied, and a session can be resumed after restarting AgentDesk.

**Status:** complete, 20 December 2026. All parts of the criterion are covered by automated tests with a stand-in for `claude` in `src-tauri/tests/agents/`, and were repeated by hand in the release build with the real Claude Code 2.1.351 in temporary projects.

Changes to the design, explained in ARCHITECTURE:

- The hook settings are passed directly instead of through a generated file.
- Approvals are shown in the session instead of a dialog, with a notice on every other screen. They are part of the session's state, so there is no separate event or list command.
- A session records whether its conversation exists, because Claude Code needs a different option in each case.
- `SIGINT` goes only to `claude`. Commands that an agent leaves running are ended with its run.
- `AgentRuntime` only describes an agent program. Services and agents now share the code that starts and stops processes.
- The `data://changed` event is still not needed.
- Forms use `FieldGroup` instead of `fieldset`, also in earlier phases. With `fieldset`, the content below it jumped at the first click.

Known limitations:

- The answer is shown as plain text, without Markdown formatting.
- The steps of a run are shown only for the latest run of a session, and not after a restart. Phase 6 stores them.
- A request can only be allowed once or denied. There is no "always allow" and no reply to the agent with the reason.
- Agents cannot ask the user a question or hand over a plan for approval, because `claude -p` does not offer these tools. In the **Plan only** mode the plan is the answer.
- Two sessions can work in the same project and can undo each other's changes. AgentDesk only warns about it until Phase 9.
- There is no limit on the number of agents that run at once.
- Changed instructions of an agent apply only to new sessions.
- Hooks inside skills, commands and subagents are not listed when a project is reviewed.
- Claude Code versions that were not tested only cause a warning.
- An agent that survived a crash of AgentDesk can only be stopped. Its output is lost, but the conversation can be continued.

### Phase 6: Activity
Event normalization, batched storage, timeline, dashboard activity.
**Done when:** recorded fixtures produce the expected events, and events are linked to the right agent and project after a restart.

### Phase 7: Git
Status, diffs in Monaco, recent commits, refresh through a file watcher, open in IDE.
**Done when:** an agent's changes can be reviewed, and a test confirms that only read-only Git commands are issued.

### Phase 8: Tasks
Tasks, assignment, dependencies with cycle detection, React Flow graph.
**Done when:** a task can be assigned and sent to an agent, and cyclic dependencies are rejected.

### Phase 9: Orchestration
Worktree isolation, then dependency-aware execution with a limit on parallel agents, then custom agent definitions and a second runtime.
**Done when:** two agents work on the same repository in separate worktrees without conflicts.

### Phase 10: Hardening
End-to-end tests, security review, performance, database recovery, leave-running option, `.deb` and AppImage packages, installation guide.
**Done when:** the package installs and runs on a clean machine without development tools.

## Testing

- **Rust unit tests:** state machines, graph checks, path validation, stream parsing.
- **Rust integration tests:** a small Python script that can print, listen on a port, ignore `SIGTERM`, spawn detached children, exit or hang. Tests run it in real scopes.
- **Frontend tests:** Vitest with the `services/` layer replaced by a mock.
- **Agent tests:** a fake `claude` program that takes the same options and answers in the same form, and recorded output of the real one for the parser. No account needed.
- **End-to-end:** WebdriverIO with the Tauri service, for a few critical flows, from Phase 10. Until then, each phase is checked by hand in the release build.

## Risks

| Risk | Likelihood | Impact | Response |
| - | - | - | - |
| Claude Code changes its flags or output | High | High | One adapter module, recorded fixtures, tested-version warning |
| `--bare` becomes the default for `-p` | Documented as planned | High | Watch release notes; see ARCHITECTURE section 5.6 |
| Parallel agents exhaust subscription limits | High | Medium | Show limits and errors clearly; cap parallel runs (Phase 9) |
| Agents conflict in a shared working tree | Medium | Medium | Warn when a second session starts in the same project, until worktrees exist |
| WebKitGTK slows down with Monaco and heavy logs | Medium | Medium | Load Monaco on demand. Logs are batched and were measured in Phase 4. |
| A package built on Ubuntu 26.04 does not run on older systems | High | Low for personal use | Build releases in an Ubuntu 22.04 container |
| Third-party terms restrict distribution | Only if distributed | High | Review Anthropic's terms before offering AgentDesk to others |
