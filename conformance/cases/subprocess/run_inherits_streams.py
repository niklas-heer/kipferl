# behaviour: subprocess.run.child-inherits-stdin-and-stdout
# stdin: "first line\nsecond line\n"
import subprocess

subprocess.run(["cat"])
print("end")
