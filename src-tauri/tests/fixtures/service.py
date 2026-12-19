"""A stand-in for a dev server, used by the tests in tests/services."""

import argparse
import os
import signal
import socket
import subprocess
import sys
import time

parser = argparse.ArgumentParser()
parser.add_argument("--port", type=int, help="accept connections on this port")
parser.add_argument("--print", default="ready", help="print this once started")
parser.add_argument("--print-env", help="print the value of this variable")
parser.add_argument("--ignore-term", action="store_true")
parser.add_argument("--detach", help="start a child in a session of its own, and write its ID here")
parser.add_argument("--exit", type=int, help="end with this code instead of running on")
parser.add_argument("--delay", type=float, default=0, help="seconds to wait before anything else")
options = parser.parse_args()

if options.ignore_term:
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
time.sleep(options.delay)
if options.detach:
    # Ignores the request to end, so only a kill of the whole group can reach it.
    child = subprocess.Popen(["setsid", "bash", "-c", "trap '' TERM; while :; do sleep 1; done"])
    with open(options.detach, "w") as file:
        file.write(str(child.pid))
if options.print_env:
    print(f"{options.print_env}={os.environ.get(options.print_env)}", flush=True)
if options.port:
    server = socket.create_server(("127.0.0.1", options.port))
print(options.print, flush=True)
if options.exit is not None:
    sys.exit(options.exit)
while True:
    time.sleep(60)
