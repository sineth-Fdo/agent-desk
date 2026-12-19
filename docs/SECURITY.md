# Security

AgentDesk runs commands and AI agents against real source code, as the logged-in user. This document states what it protects, how, and where its protection ends.

## Trust boundaries

| Component | Trust | Why |
| - | - | - |
| Rust core | Trusted | Enforces every rule in this document |
| Webview | Partly trusted | Displays untrusted text: logs, diffs, agent output |
| Registered repository | Untrusted until the user trusts it | Can contain hooks, MCP servers and scripts |
| Agent output | Untrusted | Can be influenced by anything the agent reads |
| Other processes of the same user | Out of scope | They already have the same access as AgentDesk |

**AgentDesk is not a sandbox.** Services and agents run with the user's full permissions. AgentDesk's permission model controls what AgentDesk itself starts. It does not replace or override Claude Code's permission system or the operating system's.

## Threats and controls

| Threat | Control |
| - | - |
| Malicious text in a log or diff runs script in the webview and calls commands | Strict content security policy with no remote origins and no inline scripts. Untrusted text is never rendered as HTML. Commands take IDs, not command lines. |
| Shell injection through service configuration | The command is split into a program and arguments when it is saved, and started without a shell. NUL bytes are rejected, and shell operators such as `&&`, `;` and `>` are refused with an explanation. A user who wants a shell must configure `bash -c` explicitly. |
| Path traversal | Paths are canonicalized, must exist, and must be directories. A service subdirectory or env file must still be inside its project after symlinks are resolved. |
| Opening a repository runs its code | Adding a project only reads top-level file names, `package.json` and the location of `.git`. Nothing is executed, not even Git. |
| A repository's Claude settings run code in `-p` mode | Project trust. See below. |
| An agent approves its own request | The hook bridge can only submit requests. Decisions come only from the UI. |
| Secrets appear in logs or the UI | Environment values are never logged or sent to the UI. Literal service variables are sent only to that service's edit form, not with lists. An error in an env file names the last valid variable, not the text of the line. The types that hold values cannot be printed for debugging. Command lines are kept out of the system log. |
| Killing an unrelated process | Only processes of AgentDesk's own runs are signalled, never by port or by a stored PID. Membership is checked again for each process, through a handle that a reused PID cannot redirect. |
| Git operation destroys work | Only read commands are used. `GIT_OPTIONAL_LOCKS=0` avoids interfering with the user's own Git commands. |
| Git runs a program configured by a repository | Diffs use `--no-ext-diff` and `--no-textconv`, and `core.fsmonitor` is disabled for AgentDesk's calls. |

## Project trust

In `-p` mode, Claude Code does not show its workspace trust dialog. It runs the hooks in a repository's `.claude/settings.json` and connects the servers in its `.mcp.json` without asking. AgentDesk therefore asks once per project, before the first agent run:

| Project | Flag | Effect |
| - | - | - |
| Not trusted (default) | `--setting-sources user` | The repository's settings files and `.mcp.json` are not read |
| Trusted | `--setting-sources user,project,local` | Full project configuration applies |

Not trusting a project has a visible cost: the agent also ignores the repository's `CLAUDE.md`, rules, skills and subagents, because Claude Code loads them from the same source. The UI shows this on the session so that the missing instructions are not a surprise.

The trust dialog lists the hooks and MCP servers it found. A trusted repository's hooks can also answer permission requests, so trusting a project means trusting its hooks to approve tool calls. The dialog says so.

## Permission model

| Capability | Who uses it | Policy |
| - | - | - |
| Read project files | AgentDesk (metadata, Git) | Registered projects only |
| Write project files | Agents | Claude Code's permission mode. AgentDesk itself never writes to a project. |
| Run development services | AgentDesk | Only saved configurations, started by the user or by a workspace start |
| Run shell commands | Agents | Claude Code's rules. Anything that needs approval goes to the approval dialog. |
| Git operations | AgentDesk | Read-only. Any future write operation needs explicit confirmation. |
| External resources | Agents, through Claude Code | Claude Code's rules. AgentDesk makes no network requests. |

Agents can use the `default` (ask), `acceptEdits` and `plan` permission modes. `bypassPermissions` is not offered, and the database schema rejects it.

## Credentials

- AgentDesk never reads `~/.claude/.credentials.json`, never asks for a token or password, and never offers its own Claude sign-in screen.
- `claude auth status` output includes the account's email address and organization. Only the sign-in state and method are kept.
- The login-shell environment can contain tokens. It is held in memory, passed to child processes, and excluded from logs and error messages.

## Tauri configuration

- One window with one capability file that lists each permission individually, with no wildcards. The webview may listen to events, but not send them.
- The shell, filesystem and HTTP plugins are not installed. The dialog plugin is used only for choosing a directory, and only from Rust: the webview has no permission for it.
- Navigation to remote URLs is blocked. No screen has external links yet. When one does, they will open in the system browser after a scheme check (`http` and `https` only).
- The devtools are disabled in release builds.

## Local files

- The data directory has mode `0700`, so other users cannot reach anything in it. The database, its backups and the service logs also have mode `0600`.
- The hook socket is in `$XDG_RUNTIME_DIR/agentdesk/` with mode `0600`, and the peer's user ID is checked.

## Known limits

- Service logs contain whatever the service prints, including secrets. AgentDesk cannot recognize these reliably and does not claim to. They are kept for the latest 5 runs, or until the service is deleted.
- Literal service variables are stored unencrypted in the database. Secrets belong in the login environment or an env file.
- A service gets the user's whole login environment, as it would in a terminal.
- The arguments of a command are visible to other programs while it runs, as for any process. Secrets do not belong there.
- Approval summaries show what the agent asked to run. They cannot show everything the command will do.
- `unsafe` Rust is denied at the crate level. Any exception needs a comment explaining why it is sound.

## Review checklist for each phase

- [ ] New commands validate every argument and are listed in the capability file
- [ ] No new way for text from the webview to become a command or path
- [ ] New log statements contain no environment values, prompts or tokens
- [ ] `cargo audit` and `npm audit` results reviewed
