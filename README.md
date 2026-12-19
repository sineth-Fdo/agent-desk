# AgentDesk

AgentDesk is a local desktop application for running a multi-project development workflow from one window. It registers the repositories you already have, starts and monitors their dev services, launches AI coding agents in them, and shows what those agents did.

It is built with Tauri 2, Rust, React and SQLite. There is no hosted backend and no AgentDesk account. AI agents run through the Claude Code CLI installed on your machine, which needs a network connection and your own Anthropic sign-in.

**Status:** Phase 4 (services) is complete. You can register existing repositories, group them into workspaces, and start, watch and stop their dev services, one by one or together. Agents are not implemented yet.

## Documentation

| Document | Contents |
| - | - |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Modules, frontend/backend contract, process lifecycle, Claude Code integration |
| [docs/DATABASE.md](docs/DATABASE.md) | SQLite schema, migrations, retention |
| [docs/SECURITY.md](docs/SECURITY.md) | Threat model, permission model, known limits |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Building, testing and adding features |
| [docs/IMPLEMENTATION_PLAN.md](docs/IMPLEMENTATION_PLAN.md) | Environment report, versions, phases, risks |

## Prerequisites (Ubuntu / Debian)

System libraries, from the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/):

```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

Rust, through [rustup](https://rustup.rs):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Then open a new terminal, or run `. "$HOME/.cargo/env"` in the current one. Otherwise `npm run tauri dev` fails with `failed to run 'cargo metadata'`.

You also need Node.js 22.22 or later, Git, and, for the agent features, [Claude Code](https://code.claude.com/docs) 2.1.302 or later.

## Run

```bash
npm install
npm run tauri dev
```

## What AgentDesk does not do

- It never copies, moves or deletes your repositories. Removing a project only removes its registration.
- It never ends a process that it did not start itself, for example because of the port it uses.
- It never asks for, reads or stores Claude credentials.
- It never commits, pushes, resets or discards Git changes.
