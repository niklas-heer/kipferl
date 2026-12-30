# behaviour: subprocess.check_output.returns-stdout
# behaviour: subprocess.check_call.raises-on-failure
# behaviour: subprocess.getoutput.strips-one-newline
import subprocess

print(subprocess.check_output(["printf", "a b"]), repr(subprocess.check_output("echo x", shell=True, text=True)))
try:
    subprocess.check_output(["sh", "-c", "echo o; echo e >&2; exit 2"], stderr=subprocess.PIPE, text=True)
except subprocess.CalledProcessError as error:
    print(error.returncode, repr(error.output), repr(error.stderr))
print(subprocess.call(["false"]), subprocess.check_call(["true"]))
try:
    subprocess.check_call(["false"])
except subprocess.CalledProcessError as error:
    print(error, error.stdout)
print(repr(subprocess.getoutput("echo a; echo b >&2; echo")), subprocess.getstatusoutput("exit 5"))
