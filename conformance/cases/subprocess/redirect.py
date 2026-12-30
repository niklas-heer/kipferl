# behaviour: subprocess.run.accepts-files-and-stdout-for-stderr
import subprocess

both = "echo out; echo err >&2"
with open("log.txt", "w") as log:
    subprocess.run(["sh", "-c", both], stdout=log, stderr=subprocess.STDOUT)
print(open("log.txt").read())
with open("log.txt") as log:
    print(subprocess.run(["cat"], stdin=log, stdout=subprocess.PIPE).stdout)
print(subprocess.run(["sh", "-c", both], stdout=subprocess.PIPE, stderr=subprocess.STDOUT))
print(subprocess.run(["sh", "-c", both], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE))
