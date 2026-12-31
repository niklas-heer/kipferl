# behaviour: subprocess.PIPE.keeps-the-output-for-the-caller
# behaviour: subprocess.CompletedProcess.returncode.is-the-status-or-the-signal
# behaviour: subprocess.CompletedProcess.stderr.is-none-unless-asked-for
# behaviour: subprocess.TimeoutExpired.names-the-command-and-the-limit
# behaviour: subprocess.Popen.stdout.can-be-read-line-by-line
import subprocess

done = subprocess.run(["sh", "-c", "echo out; echo err >&2; exit 3"], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
print(done.returncode, done.stdout, done.stderr, done)
print(subprocess.run(["true"]).returncode, subprocess.run(["sh", "-c", "kill -9 $$"]).returncode)
half = subprocess.run(["sh", "-c", "echo out; echo err >&2"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
print(repr(half.stdout), half.stderr, half.returncode)
try:
    done.check_returncode()
except subprocess.CalledProcessError as error:
    print(error, error.returncode, error.stderr)
try:
    subprocess.run(["sleep", "5"], timeout=0.2, stdout=subprocess.PIPE)
except subprocess.TimeoutExpired as error:
    print(error, error.cmd, error.timeout, error.output)
child = subprocess.Popen(["printf", "one\ntwo\nthree"], stdout=subprocess.PIPE, text=True)
print(repr(child.stdout.readline()), [line for line in child.stdout], child.wait(), child.stdout.read() == "")
child.stdout.close()
print(subprocess.Popen(["true"]).stdout)
