# Development

Install the [prerequisites](../README.md#prerequisites-ubuntu--debian) first, then:

```bash
npm install
npm run tauri dev
```

The first run compiles all Rust dependencies and takes several minutes. Later runs take seconds. React changes appear immediately, and Rust changes restart the application.

## Commands

| Command | Purpose |
| - | - |
| `npm run tauri dev` | Run the application with live reload |
| `npm run tauri build` | Build the release binary and `.deb` package |
| `npm test` | Frontend tests |
| `npm run typecheck`, `npm run lint` | Frontend static checks |
| `npm run check:bindings` | Check that the generated TypeScript types match Rust |

Run these in `src-tauri/`:

| Command | Purpose |
| - | - |
| `cargo test` | Rust tests. Also regenerates `src/types/generated/`. Needs `python3`. |
| `cargo test --test services` | Only the tests of services, which start real processes |
| `cargo test --test agents` | Only the tests of agents, which start a stand-in for `claude` |
| `cargo clippy --all-targets -- -D warnings` | Lints |
| `cargo fmt --check` | Formatting |

## Data location

The application stores its data in `~/.local/share/dev.agentdesk.desktop/`. To develop with separate data, set another location:

```bash
XDG_DATA_HOME=/tmp/agentdesk-dev npm run tauri dev
```

Only one instance runs at a time. Starting a second one focuses the first, even if their data locations differ.

## Logs

Logs go to the terminal and to `logs/` in the data directory, one file per day, kept for 7 days. Set the level with `AGENTDESK_LOG`, for example `AGENTDESK_LOG=agentdesk_lib=debug`.

The output of services is not part of these files. It is in `logs/services/<service id>/`, one file per run.

## Service tests

The tests in `src-tauri/tests/services/` start `tests/fixtures/service.py` in systemd scopes, like the application does. They use temporary directories and free ports. Where no systemd user session exists, for example in a container, they use the reduced containment instead.

To see the scopes of a running AgentDesk, use `systemctl --user list-units 'agentdesk-*'`.

## Agent tests

No test uses your Claude account. The tests in `src-tauri/tests/agents/` put `tests/fixtures/claude.py` into the `PATH` as `claude`. It accepts the options that AgentDesk passes, and the first word of the prompt decides what it does, for example `run` asks for permission to run a command.

To try the application without using your plan's limits, put a link named `claude` to this script first in the `PATH` of your login shell and set `FAKE_CLAUDE_HOME` to an empty directory. Remove both afterwards.

`tests/fixtures/claude/` holds recorded output of the real program, which the parser is tested with. When a new version of Claude Code is supported:

1. Compare its changelog with ARCHITECTURE, sections 5.1 to 5.6.
2. Run a few prompts in an empty directory with the options from section 5.1. Cover an allowed, a denied and an interrupted command, and a resumed session. This uses your plan's limits.
3. Update the recordings. Remove identifiers, paths and account data first.
4. Change `TESTED` in `src-tauri/src/agents/claude_code.rs`.

## Adding a command

1. Put the logic in `application/`, with tests.
2. Add a handler in `commands/` that calls it and returns `Result<T, AppError>`.
3. Register it in `commands/mod.rs`, list it in `build.rs`, and allow it in `capabilities/main.json`. If one is missing, the call is rejected.
4. Derive `TS` with `#[ts(export)]` on new types and run `cargo test`.
5. Add a method to `src/services/ipc.ts`. ESLint rejects Tauri imports anywhere else.
6. Cover the command in `src-tauri/tests/ipc/`.

## Adding a migration

Add a numbered file to `src-tauri/migrations/` and append it to `MIGRATIONS` in `infrastructure/database/mod.rs`. Never edit a migration that has been released.

## Dependency versions

`package.json` and `Cargo.toml` hold back TypeScript (6.0) and rusqlite (0.43) on purpose. The reasons are in the [implementation plan](IMPLEMENTATION_PLAN.md#versions).

The project `.npmrc` selects the public npm registry, so a private registry in your user configuration does not affect this repository.
