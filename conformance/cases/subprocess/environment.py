# behaviour: subprocess.run.env-replaces-the-environment
# env: OUTER=1
import os
import subprocess

show = ["sh", "-c", "echo [$OUTER] [$INNER]"]
print(subprocess.run(show, capture_output=True, text=True).stdout)
print(subprocess.run(show, env={"INNER": "2", "PATH": os.environ["PATH"]}, capture_output=True, text=True).stdout)
print(subprocess.run(show, env={**os.environ, "INNER": "3"}, capture_output=True, text=True).stdout)
