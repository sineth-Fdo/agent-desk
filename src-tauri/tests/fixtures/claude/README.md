Output of `claude -p --output-format stream-json --verbose`, recorded on 19 December 2026 with Claude Code 2.1.351 in an empty test project. Identifiers, paths, usage numbers and fields that AgentDesk does not read were removed or replaced.

| File | What happened |
| - | - |
| `allowed.jsonl` | A command was allowed by the permission hook |
| `denied.jsonl` | A command was denied by the permission hook |
| `edited.jsonl` | A file was read and changed |
| `interrupted.jsonl` | `SIGINT` while a command ran. Exit code 0. |
| `unknown_model.jsonl` | `--model no-such-model`. Exit code 1. |
| `unknown_conversation.jsonl` | `--resume` with an ID that does not exist. Exit code 1. |
| `signed_out.jsonl` | Run with an empty configuration directory. Exit code 1. |
