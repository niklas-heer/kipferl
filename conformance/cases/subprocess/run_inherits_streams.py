# behaviour: subprocess.run.child-inherits-stdin-and-stdout
# stdin: "first line\nsecond line\n"
# known-failure: a child does not inherit stdin and stdout
# known-signature: stdout line 1: expected 'first line', got 'end'
import subprocess

subprocess.run(["cat"])
print("end")
