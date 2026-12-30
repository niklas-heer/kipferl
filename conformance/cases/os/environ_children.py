# behaviour: os.environ.reaches-child-processes
# known-failure: subprocess.run() has no text=
# known-signature: TypeError: 'text' is an invalid keyword argument for run()
import os
import subprocess

os.environ["GREETING"] = "hello"
print(subprocess.run(["sh", "-c", "echo $GREETING"], capture_output=True, text=True).stdout)
del os.environ["GREETING"]
print(subprocess.run(["sh", "-c", "echo [$GREETING]"], capture_output=True, text=True).stdout)
