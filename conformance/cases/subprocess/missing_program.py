# behaviour: subprocess.run.names-the-missing-program
# file: data.txt "not a program"
import os
import subprocess

for command, directory in [(["missing-tool"], None), (["./missing"], None), (["true"], "missing-dir"), (["./data.txt"], None)]:
    try:
        subprocess.run(command, cwd=directory)
    except OSError as error:
        print(type(error).__name__, error.errno, error.filename)
try:
    subprocess.run(["true"], env={"PATH": "/nowhere"})
except FileNotFoundError as error:
    print(error)
