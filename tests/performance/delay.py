"""Add one fixed delay to each response on a local pipe, preserving pipelining."""
import os
import queue
import subprocess
import sys
import threading
import time

server = subprocess.Popen([sys.argv[1]], stdout=subprocess.PIPE)
delay = float(sys.argv[2]) / 1000
pending = queue.Queue(maxsize=2048)


def receive():
    while packet := os.read(server.stdout.fileno(), 65536):
        pending.put((time.monotonic() + delay, packet))
    pending.put(None)


threading.Thread(target=receive, daemon=True).start()
try:
    while item := pending.get():
        due, data = item
        remaining = due - time.monotonic()
        if remaining > 0:
            time.sleep(remaining)
        sys.stdout.buffer.write(data)
        sys.stdout.buffer.flush()
finally:
    server.wait()
