# behaviour: subprocess.run.timeout-kills-the-child
import subprocess

try:
    subprocess.run(["sh", "-c", "echo part; exec sleep 3"], capture_output=True, timeout=0.5)
except subprocess.TimeoutExpired as error:
    print(error, error.args)
    print(error.cmd, error.timeout, error.output, error.stderr)
process = subprocess.Popen(["sleep", "3"])
try:
    process.wait(timeout=0.1)
except subprocess.TimeoutExpired as error:
    print(error, process.returncode)
process.kill()
print(process.wait())
