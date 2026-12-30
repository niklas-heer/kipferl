# behaviour: subprocess.run.text-decodes-output
import subprocess

result = subprocess.run(["printf", "a\\nb\\n"], capture_output=True, text=True)
print(type(result).__name__, result.returncode)
print(repr(result.stdout), repr(result.stderr))
