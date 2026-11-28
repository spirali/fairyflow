#!/usr/bin/env python3
"""A stand-in for an image editor in tests.

Appends its arguments, one call per line, to the file named by
FAIRYFLOW_FAKE_EDITOR_LOG. Exits at once with FAIRYFLOW_FAKE_EDITOR_EXIT when that is set,
otherwise stays alive until a file named like the log plus ".quit" exists.
"""

import json
import os
import sys
import time

log = os.environ.get("FAIRYFLOW_FAKE_EDITOR_LOG")
if log:
    with open(log, "a", encoding="utf-8") as out:
        out.write(json.dumps(sys.argv[1:]) + "\n")

code = os.environ.get("FAIRYFLOW_FAKE_EDITOR_EXIT")
if code is not None:
    sys.exit(int(code))

quit_file = (log or "fake_editor") + ".quit"
deadline = time.monotonic() + 600
while not os.path.exists(quit_file) and time.monotonic() < deadline:
    time.sleep(0.05)
