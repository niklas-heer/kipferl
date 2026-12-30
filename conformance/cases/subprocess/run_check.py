# behaviour: subprocess.run.check-raises-on-failure
# known-failure: run() has no check=, and CalledProcessError does not exist
# known-signature: AttributeError: 'module' object has no attribute 'CalledProcessError'
import subprocess

for command in ("exit 0", "echo out; echo err >&2; exit 3"):
    try:
        done = subprocess.run(["sh", "-c", command], check=True, capture_output=True)
        print("returned", done.returncode, done.stdout)
    except subprocess.CalledProcessError as error:
        print(type(error).__name__, error.args, str(error))
        print(error.returncode, error.cmd, error.output, error.stdout, error.stderr)
