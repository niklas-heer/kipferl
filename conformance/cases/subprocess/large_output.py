# behaviour: subprocess.Popen.communicate.moves-large-data-both-ways
import subprocess

command = "head -c 3000000 /dev/zero >&2; cat"
process = subprocess.Popen(
    ["sh", "-c", command], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE
)
output, errors = process.communicate(b"x" * 3000000)
print(len(output), len(errors), output[:3], process.returncode)
result = subprocess.run(["head", "-c", "2000000", "/dev/zero"], capture_output=True)
print(len(result.stdout), result.stderr)
