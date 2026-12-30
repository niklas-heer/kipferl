# behaviour: builtins.open.is-kept-by-later-imports
import builtins
import sys

names = ["open", "print", "input", "len", "sorted", "ValueError", "OSError"]
before = [getattr(builtins, name) for name in names]
streams = [sys.stdin, sys.stdout, sys.stderr]

import time
import json
import os.path
import os
import pathlib
import tempfile
import subprocess
import io
import csv
import logging

for name, value in zip(names, before):
    print(name, getattr(builtins, name) is value)
print(io.open is before[0], [sys.stdin, sys.stdout, sys.stderr] == streams)
with open("out.txt", mode="w", encoding="utf-8", newline="\n") as handle:
    print(handle.write("one\n"), handle.encoding)
print(os.path.basename(pathlib.Path("a/b")), json.dumps([1]), time.time() > 0)
