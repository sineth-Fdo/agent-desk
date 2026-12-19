#!/usr/bin/env python3
"""Stands in for Claude Code in tests. Accepts the options that AgentDesk passes and answers in the
same form. What it does depends on the first word of the prompt."""

import json
import os
import signal
import subprocess
import sys
import time

arguments = sys.argv[1:]
home = os.environ["FAKE_CLAUDE_HOME"]

if arguments == ["--version"]:
    print("2.1.351 (Claude Code)")
    sys.exit(0)
if arguments == ["auth", "status"]:
    signed_in = not os.path.exists(f"{home}/signed-out")
    method = "claude.ai" if signed_in else "none"
    print(json.dumps({"loggedIn": signed_in, "authMethod": method, "email": "me@example.com"}))
    sys.exit(0 if signed_in else 1)
if arguments == ["auth", "login"]:
    os.remove(f"{home}/signed-out")
    sys.exit(0)

options = {}
rest = iter(arguments)
for argument in rest:
    name, equals, value = argument.partition("=")
    if name in ("-p", "--verbose"):
        continue
    options[name] = value if equals else next(rest)


def say(**message):
    print(json.dumps(message), flush=True)


def finish(code=0, **result):
    values = {"subtype": "success", "is_error": False, "total_cost_usd": 0.01, **result}
    say(type="result", session_id=session, **values)
    sys.exit(code)


def text(words):
    say(type="assistant", message={"content": [{"type": "text", "text": words}]})


session = options.get("--session-id") or options["--resume"]
conversation = f"{home}/{session}"
if "--resume" in options and not os.path.exists(conversation):
    message = f"No conversation found with session ID: {session}"
    print(message, file=sys.stderr)
    finish(
        1,
        subtype="error_during_execution",
        is_error=True,
        errors=[message],
        startup_failure_reason="resume_target_not_found",
    )
if "--session-id" in options and os.path.exists(conversation):
    print(f"Error: Session ID {session} is already in use.", file=sys.stderr)
    sys.exit(1)

prompt = sys.stdin.read()
with open(conversation, "a") as file:
    file.write(prompt + "\n")
with open(f"{home}/last-arguments", "w") as file:
    json.dump(arguments, file)
say(
    type="system",
    subtype="init",
    session_id=session,
    model=options.get("--model", "default-model"),
    permissionMode=options["--permission-mode"],
    claude_code_version="2.1.351",
)


def interrupted(*_):
    finish(
        subtype="error_during_execution",
        is_error=True,
        terminal_reason="aborted_tools",
        errors=["[ede_diagnostic] result_type=user"],
    )


signal.signal(signal.SIGINT, interrupted)
word, _, what = prompt.partition(" ")

if word == "recall":
    with open(conversation) as file:
        answer = " | ".join(file.read().splitlines())
    text(answer)
    finish(result=answer)
elif word == "run":
    # Asks for permission for a command, the way Claude Code does.
    call = {"command": what, "description": "Test"}
    tool = {"type": "tool_use", "id": "call-1", "name": "Bash", "input": call}
    say(type="assistant", message={"content": [tool]})
    [group] = json.loads(options["--settings"])["hooks"]["PermissionRequest"]
    [hook] = group["hooks"]
    request = {"hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": call}
    answer = subprocess.run(
        [hook["command"], *hook["args"]],
        input=json.dumps(request).encode(),
        stdout=subprocess.PIPE,
        timeout=hook["timeout"],
    )
    decision = {"behavior": "deny", "message": "The hook failed."}
    if answer.returncode == 0:
        decision = json.loads(answer.stdout)["hookSpecificOutput"]["decision"]
    allowed = decision["behavior"] == "allow"
    if allowed:
        subprocess.run(what, shell=True, check=True)
    output = "done" if allowed else decision["message"]
    block = {"type": "tool_result", "tool_use_id": "call-1", "is_error": not allowed}
    say(type="user", message={"content": [{**block, "content": output}]})
    finish(result=output)
elif word == "work":
    subprocess.run(["sleep", "300"])
elif word == "stubborn":
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    text("I do not stop.")
    while True:
        time.sleep(1)
elif word == "leave":
    subprocess.Popen(["setsid", "sleep", "300"], stdout=sys.stderr)
    finish(result="Left something running.")
elif word == "crash":
    print("Something broke.", file=sys.stderr)
    sys.exit(3)
elif word == "environment":
    finish(result=json.dumps(dict(os.environ)))
else:
    text(f"You said: {prompt}")
    finish(result=f"You said: {prompt}")
