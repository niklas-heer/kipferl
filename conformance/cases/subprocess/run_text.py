# behaviour: subprocess.run.text-decodes-output
# known-failure: run() returns a dict and has no text=
# known-signature: TypeError: 'text' is an invalid keyword argument for run()
import subprocess

result = subprocess.run(["printf", "a\\nb\\n"], capture_output=True, text=True)
print(type(result).__name__, result.returncode)
print(repr(result.stdout), repr(result.stderr))
