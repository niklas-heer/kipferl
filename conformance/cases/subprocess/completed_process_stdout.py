# behaviour: subprocess.CompletedProcess.stdout.holds-captured-bytes
# known-failure: run() returns a dict
# known-signature: AttributeError: 'dict' object has no attribute 'stdout'
import subprocess

done = subprocess.run(["printf", "one\\ntwo"], capture_output=True)
print(type(done).__name__, repr(done.stdout), repr(done.stderr), done.args)
quiet = subprocess.run(["true"])
print(repr(quiet.stdout), repr(quiet.stderr))
