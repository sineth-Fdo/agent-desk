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
| An agent asks in the name of another one | A request is accepted only from a process of the run that it names. |
| A request is approved by accident, or without the user seeing all of it | The buttons react only after the request has been visible for 0.7 seconds, and requests appear one at a time. The whole input of the tool is shown. Invisible characters and ones that change the text direction are made visible. If the input is too long to show, the request says so. |
| AgentDesk fails while an agent waits for permission | The call is denied. A decision is recorded before it is passed on. |
| A prompt or an instruction is taken for an option of `claude` | Prompts go to the standard input. Other text is joined to its option with `=`. Nothing passes through a shell. |
| Secrets appear in logs or the UI | Environment values are never logged or sent to the UI. Literal service variables are sent only to that service's edit form, not with lists. An error in an env file names the last valid variable, not the text of the line. The types that hold values cannot be printed for debugging. Command lines are kept out of the system log. |
| Killing an unrelated process | Only processes of AgentDesk's own runs are signalled, never by port or by a stored PID. Membership is checked again for each process, through a handle that a reused PID cannot redirect. |
| Git operation destroys work | Only read commands are used. `GIT_OPTIONAL_LOCKS=0` avoids interfering with the user's own Git commands. |
| Git runs a program configured by a repository | Diffs use `--no-ext-diff` and `--no-textconv`, and `core.fsmonitor` is disabled for AgentDesk's calls. |

## Project trust

In `-p` mode, Claude Code does not show its workspace trust dialog. It runs the hooks in a repository's `.claude/settings.json` and connects the servers in its `.mcp.json` without asking. AgentDesk therefore does not let it read them until the user trusts the project:

| Project | Flag | Effect |
| - | - | - |
| Not trusted (default) | `--setting-sources user` | The repository's settings files and `.mcp.json` are not read |
| Trusted | `--setting-sources user,project,local` | Full project configuration applies |

Not trusting a project has a visible cost: the agent also ignores the repository's `CLAUDE.md`, rules, skills and subagents, because Claude Code loads them from the same source. The form for a new session says so, and lets the user review and trust the project. This was confirmed with the real CLI: in a project that is not trusted, a `SessionStart` hook did not run and `CLAUDE.md` was not known to the agent. After trusting the same files, both were used.

The review lists what AgentDesk found: hooks and MCP servers with their commands, other settings that can run programs or allow tool calls, and instructions and extensions by name. The limits of this list:

- Skills, commands and subagents can contain hooks of their own. The review names these files, but not what is in them, and says so.
- Trust covers the project, not the files as they are now. What arrives later, for example with a pull, is used without asking again.
- A trusted project's hooks can also answer permission requests, so trusting a project means trusting its hooks to approve tool calls. The review says so.

Trust can be withdrawn at any time, which applies from the next prompt. It is also withdrawn when the project is removed from AgentDesk. It is separate from Claude Code's own trust dialog: `permissions.allow` rules of a project only count if the user also accepted that dialog.

## Permission model

| Capability | Who uses it | Policy |
| - | - | - |
| Read project files | AgentDesk (metadata, Git) | Registered projects only |
| Write project files | Agents | Claude Code's permission mode. AgentDesk itself never writes to a project. |
| Run development services | AgentDesk | Only saved configurations, started by the user or by a workspace start |
| Run shell commands | Agents | Claude Code's rules. Anything that needs approval is shown in the session, with a notice on every other screen. |
| Git operations | AgentDesk | Read-only. Any future write operation needs explicit confirmation. |
| External resources | Agents, through Claude Code | Claude Code's rules. AgentDesk makes no network requests. |

Agents can use the `default` (ask), `acceptEdits` and `plan` permission modes. `bypassPermissions` is not offered, and the database schema rejects it. A request can be allowed once or denied. There is no permanent permission in AgentDesk; rules in the user's own Claude Code settings do that, and they apply to agents too.

## Credentials

- AgentDesk never reads `~/.claude/.credentials.json`, never asks for a token or password, and never offers its own Claude sign-in screen.
- Signing in happens in the user's own terminal, with `claude auth login`.
- `claude auth status` output includes the account's email address and organization. Only the sign-in state and method are kept.
- The login-shell environment can contain tokens. It is held in memory, passed to child processes, and excluded from logs and error messages.

## Tauri configuration

- One window with one capability file that lists each permission individually, with no wildcards. The webview may listen to events, but not send them.
- The shell, filesystem and HTTP plugins are not installed. The dialog plugin is used only for choosing a directory, and only from Rust: the webview has no permission for it.
- Navigation to remote URLs is blocked. No screen has external links yet. When one does, they will open in the system browser after a scheme check (`http` and `https` only).
- The devtools are disabled in release builds.

## Local files

- The data directory has mode `0700`, so other users cannot reach anything in it. The database, its backups and the service logs also have mode `0600`.
- The hook socket is in `$XDG_RUNTIME_DIR/agentdesk/` with mode `0600`, and the sender's user ID and process are checked.

## Known limits

- Service logs contain whatever the service prints, including secrets. AgentDesk cannot recognize these reliably and does not claim to. They are kept for the latest 5 runs, or until the service is deleted.
- Literal service variables are stored unencrypted in the database. Secrets belong in the login environment or an env file.
- A service gets the user's whole login environment, as it would in a terminal.
- The arguments of a command are visible to other programs while it runs, as for any process. Secrets do not belong there.
- The same is true for an agent's instructions, its model and its session ID. Prompts are not visible this way.
- Prompts, answers and instructions are stored unencrypted in the database.
- An approval shows what the agent asked to run. It cannot show everything the command will do.
- In the **Ask** mode, Claude Code still runs commands without asking that it considers harmless, such as reading a file.
- Network requests of commands in Claude Code's sandbox do not go through the approval hook, according to its documentation. AgentDesk cannot ask you about them.
- An agent runs with the user's rights, so a command that the user allowed could also reach AgentDesk's database.
- `unsafe` Rust is denied at the crate level. Any exception needs a comment explaining why it is sound.

## Review checklist for each phase

- [ ] New commands validate every argument and are listed in the capability file
- [ ] No new way for text from the webview to become a command or path
- [ ] New log statements contain no environment values, prompts or tokens
- [ ] `cargo audit` and `npm audit` results reviewed
